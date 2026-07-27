use image::{
    codecs::jpeg::JpegEncoder, imageops::FilterType, ExtendedColorType, ImageBuffer, Rgba,
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::mpsc::{self, SyncSender},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_MULTITHREADED,
    },
    UI::{
        Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Subtree},
        HiDpi::GetDpiForWindow,
        WindowsAndMessaging::{
            GetWindow, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible, GW_HWNDNEXT,
        },
    },
};
use windows_capture::{
    capture::{Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings,
        MinimumUpdateIntervalSettings, SecondaryWindowSettings, Settings,
    },
    window::Window,
};

const FRAME_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_WINDOW_SEARCH_DEPTH: usize = 256;
const MAX_VISION_EDGE: u32 = 1_600;
const VISION_JPEG_QUALITY: u8 = 82;

pub struct ObservationCapture {
    pub snapshot: ObservationSnapshot,
    pub sanitized_jpeg: Option<Vec<u8>>,
    pub signature: ObservationSignature,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ObservationSignature {
    pub(crate) window_id: u64,
    pub(crate) fingerprint: FrameFingerprint,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FrameFingerprint(pub(crate) u64);

impl FrameFingerprint {
    pub(crate) fn hamming_distance(self, other: Self) -> u32 {
        (self.0 ^ other.0).count_ones()
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ObservationSnapshot {
    pub captured_at_ms: u64,
    pub frame_width: u32,
    pub frame_height: u32,
    pub window_rect: WindowRect,
    pub window_dpi: u32,
    pub secondary_windows_excluded: bool,
    pub provider_upload_allowed: bool,
    pub safety: SafetyAssessment,
    pub uia: UiaSummary,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SafetyAssessment {
    pub scene: SensitiveScene,
    pub blocked: bool,
    pub frame_sanitized: bool,
    pub password_mask_regions: Vec<FrameRect>,
    pub upload_block_reasons: Vec<UploadBlockReason>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SensitiveScene {
    Standard,
    Credentials,
    Payment,
    PrivateMessaging,
    BlockedApplication,
    UnverifiedApplication,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UploadBlockReason {
    SensitiveApplication,
    ApplicationIdentityUnavailable,
    SecondaryWindowsIncluded,
    PasswordMaskIncomplete,
    VisualProviderNotConnected,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WindowRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FrameRect {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UiaSummary {
    pub total_nodes: u32,
    pub non_password_nodes_with_bounds: u32,
    pub password_controls: u32,
    pub password_controls_redacted: bool,
    pub non_password_control_type_counts: BTreeMap<i32, u32>,
}

#[derive(Clone)]
struct FrameSummary {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    password_mask_regions: Vec<FrameRect>,
}

struct OneFrameCapture {
    sender: SyncSender<Result<FrameSummary, String>>,
    window_rect: WindowRect,
    password_bounds: Vec<ScreenRect>,
}

struct CaptureFlags {
    sender: SyncSender<Result<FrameSummary, String>>,
    window_rect: WindowRect,
    password_bounds: Vec<ScreenRect>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ScreenRect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

struct UiaAnalysis {
    summary: UiaSummary,
    password_bounds: Vec<ScreenRect>,
}

impl GraphicsCaptureApiHandler for OneFrameCapture {
    type Flags = CaptureFlags;
    type Error = String;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self {
            sender: ctx.flags.sender,
            window_rect: ctx.flags.window_rect,
            password_bounds: ctx.flags.password_bounds,
        })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        capture_control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let summary = frame
            .buffer()
            .map_err(|error| error.to_string())
            .and_then(|mut buffer| {
                let width = buffer.width();
                let height = buffer.height();
                let row_pitch = buffer.row_pitch();
                let password_mask_regions = map_password_bounds_to_frame(
                    &self.password_bounds,
                    self.window_rect,
                    width,
                    height,
                );
                let pixels = buffer.as_raw_buffer();
                mask_bgra_regions(pixels, row_pitch, &password_mask_regions);
                let rgba = compact_bgra_as_rgba(pixels, row_pitch, width, height)?;
                Ok(FrameSummary {
                    width,
                    height,
                    rgba,
                    password_mask_regions,
                })
            });
        let _ = self.sender.send(summary);
        capture_control.stop();
        Ok(())
    }
}

pub fn capture_foreground_window(
    visual_provider_connected: bool,
) -> Result<ObservationCapture, String> {
    let foreground = Window::foreground().map_err(|error| error.to_string())?;
    let mut hwnd = HWND(foreground.as_raw_hwnd());
    let own_process_id = std::process::id();

    for _ in 0..MAX_WINDOW_SEARCH_DEPTH {
        if is_external_visible_window(hwnd, own_process_id) {
            let window = Window::from_raw_hwnd(hwnd.0 as *mut c_void);
            match capture_window(window, hwnd, visual_provider_connected) {
                Ok(snapshot) => return Ok(snapshot),
                Err(error) if is_uncapturable_window_error(&error) => {}
                Err(error) => return Err(error),
            }
        }
        hwnd = unsafe { GetWindow(hwnd, GW_HWNDNEXT) }
            .map_err(|_| "没有找到可观察的外部窗口。".to_string())?;
    }

    Err("没有找到可观察的外部窗口。".to_string())
}

fn capture_window(
    window: Window,
    hwnd: HWND,
    visual_provider_connected: bool,
) -> Result<ObservationCapture, String> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }
        .map_err(|error| format!("无法读取目标窗口边界：{error}"))?;
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        return Err("无法读取目标窗口 DPI。".to_string());
    }

    let window_rect = WindowRect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    };
    let scene = window
        .process_name()
        .map(|name| classify_application(&name))
        .unwrap_or(SensitiveScene::UnverifiedApplication);
    let uia = analyze_uia(hwnd);
    let (frame, secondary_windows_excluded) =
        capture_one_frame(window, window_rect, uia.password_bounds)?;
    if frame.width == 0 || frame.height == 0 || frame.rgba.is_empty() {
        return Err("捕获到的窗口帧为空。".to_string());
    }

    let safety = assess_safety(
        visual_provider_connected,
        scene,
        secondary_windows_excluded,
        uia.summary.password_controls,
        uia.summary.password_controls_redacted,
        frame.password_mask_regions.clone(),
    );

    let provider_upload_allowed = !safety.blocked;
    let fingerprint = fingerprint_frame(&frame)?;
    let sanitized_jpeg = provider_upload_allowed
        .then(|| encode_vision_jpeg(&frame))
        .transpose()?;
    Ok(ObservationCapture {
        snapshot: ObservationSnapshot {
            captured_at_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis()
                .min(u128::from(u64::MAX)) as u64,
            frame_width: frame.width,
            frame_height: frame.height,
            window_rect,
            window_dpi: dpi,
            secondary_windows_excluded,
            provider_upload_allowed,
            safety,
            uia: uia.summary,
        },
        sanitized_jpeg,
        signature: ObservationSignature {
            window_id: hwnd.0 as usize as u64,
            fingerprint,
        },
    })
}

fn is_uncapturable_window_error(error: &str) -> bool {
    error.contains("Failed to convert item to `GraphicsCaptureItem`")
}

fn is_external_visible_window(hwnd: HWND, own_process_id: u32) -> bool {
    let mut process_id = 0;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process_id)) };
    if process_id == own_process_id || !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return false;
    }

    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok()
        && rect.right > rect.left
        && rect.bottom > rect.top
}

fn capture_one_frame(
    window: Window,
    window_rect: WindowRect,
    password_bounds: Vec<ScreenRect>,
) -> Result<(FrameSummary, bool), String> {
    match capture_with_secondary_window_setting(
        window,
        SecondaryWindowSettings::Exclude,
        window_rect,
        password_bounds.clone(),
    ) {
        Ok(frame) => Ok((frame, true)),
        Err(error) if error.contains("secondary windows is not supported") => {
            // IncludeSecondaryWindows was added in Windows 11 24H2 and defaults to false.
            // Earlier capture sessions are target-only, so the legacy default is equivalent
            // to explicitly excluding secondary windows.
            capture_with_secondary_window_setting(
                window,
                SecondaryWindowSettings::Default,
                window_rect,
                password_bounds,
            )
            .map(|frame| (frame, true))
        }
        Err(error) => Err(error),
    }
}

fn capture_with_secondary_window_setting(
    window: Window,
    secondary_window_setting: SecondaryWindowSettings,
    window_rect: WindowRect,
    password_bounds: Vec<ScreenRect>,
) -> Result<FrameSummary, String> {
    let (sender, receiver) = mpsc::sync_channel(1);
    let settings = Settings::new(
        window,
        CursorCaptureSettings::WithoutCursor,
        DrawBorderSettings::WithoutBorder,
        secondary_window_setting,
        MinimumUpdateIntervalSettings::Default,
        DirtyRegionSettings::Default,
        ColorFormat::Bgra8,
        CaptureFlags {
            sender,
            window_rect,
            password_bounds,
        },
    );
    let capture = OneFrameCapture::start_free_threaded(settings)
        .map_err(|error| format!("无法启动窗口捕获：{error}"))?;
    let summary = receiver
        .recv_timeout(FRAME_TIMEOUT)
        .map_err(|_| "等待窗口内存帧超时。".to_string())?;
    capture
        .stop()
        .map_err(|error| format!("无法停止窗口捕获：{error}"))?;
    summary
}

fn analyze_uia(hwnd: HWND) -> UiaAnalysis {
    if unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }.is_err() {
        return unavailable_uia_analysis();
    }
    let result = (|| unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let root = automation.ElementFromHandle(hwnd)?;
        let condition = automation.CreateTrueCondition()?;
        let nodes = root.FindAll(TreeScope_Subtree, &condition)?;
        let total_nodes = nodes.Length()?;
        let mut summary = UiaSummary {
            total_nodes: total_nodes as u32,
            non_password_nodes_with_bounds: 0,
            password_controls: 0,
            password_controls_redacted: true,
            non_password_control_type_counts: BTreeMap::new(),
        };
        let mut password_bounds = Vec::new();

        for index in 0..total_nodes {
            let element = match nodes.GetElement(index) {
                Ok(element) => element,
                Err(_) => {
                    summary.password_controls_redacted = false;
                    continue;
                }
            };
            let is_password = match element.CurrentIsPassword() {
                Ok(value) => value.as_bool(),
                Err(_) => {
                    summary.password_controls_redacted = false;
                    continue;
                }
            };
            if should_redact_password_control(is_password) {
                summary.password_controls += 1;
                match element.CurrentBoundingRectangle() {
                    Ok(bounds) if bounds.right > bounds.left && bounds.bottom > bounds.top => {
                        password_bounds.push(ScreenRect {
                            left: bounds.left,
                            top: bounds.top,
                            right: bounds.right,
                            bottom: bounds.bottom,
                        });
                    }
                    _ => summary.password_controls_redacted = false,
                }
                continue;
            }

            if let Ok(control_type) = element.CurrentControlType() {
                *summary
                    .non_password_control_type_counts
                    .entry(control_type.0)
                    .or_insert(0) += 1;
            }
            if let Ok(bounds) = element.CurrentBoundingRectangle() {
                if bounds.right > bounds.left && bounds.bottom > bounds.top {
                    summary.non_password_nodes_with_bounds += 1;
                }
            }
        }

        Ok::<_, windows::core::Error>(UiaAnalysis {
            summary,
            password_bounds,
        })
    })();
    unsafe { CoUninitialize() };
    result.unwrap_or_else(|_| unavailable_uia_analysis())
}

fn unavailable_uia_analysis() -> UiaAnalysis {
    UiaAnalysis {
        summary: UiaSummary {
            total_nodes: 0,
            non_password_nodes_with_bounds: 0,
            password_controls: 0,
            password_controls_redacted: false,
            non_password_control_type_counts: BTreeMap::new(),
        },
        password_bounds: Vec::new(),
    }
}

fn classify_application(process_name: &str) -> SensitiveScene {
    let process_name = process_name
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(process_name)
        .trim_end_matches(".exe")
        .to_ascii_lowercase();

    match process_name.as_str() {
        "1password" | "bitwarden" | "credentialuibroker" | "dashlane" | "keepass" | "keepassxc"
        | "lastpass" => SensitiveScene::Credentials,
        "alipay" | "paypal" | "wechatpay" => SensitiveScene::Payment,
        "discord" | "qq" | "signal" | "slack" | "teams" | "telegram" | "wechat" | "weixin"
        | "whatsapp" => SensitiveScene::PrivateMessaging,
        "anydesk" | "mstsc" | "rustdesk" | "teamviewer" => SensitiveScene::BlockedApplication,
        "brave" | "chrome" | "firefox" | "iexplore" | "msedge" | "opera" | "vivaldi" => {
            SensitiveScene::UnverifiedApplication
        }
        _ => SensitiveScene::Standard,
    }
}

fn assess_safety(
    visual_provider_connected: bool,
    scene: SensitiveScene,
    secondary_windows_excluded: bool,
    password_controls: u32,
    password_controls_redacted: bool,
    password_mask_regions: Vec<FrameRect>,
) -> SafetyAssessment {
    let mut upload_block_reasons = Vec::new();
    if !visual_provider_connected {
        upload_block_reasons.push(UploadBlockReason::VisualProviderNotConnected);
    }
    match scene {
        SensitiveScene::Credentials
        | SensitiveScene::Payment
        | SensitiveScene::PrivateMessaging
        | SensitiveScene::BlockedApplication => {
            upload_block_reasons.push(UploadBlockReason::SensitiveApplication);
        }
        SensitiveScene::UnverifiedApplication => {
            upload_block_reasons.push(UploadBlockReason::ApplicationIdentityUnavailable);
        }
        SensitiveScene::Standard => {}
    }
    if !secondary_windows_excluded {
        upload_block_reasons.push(UploadBlockReason::SecondaryWindowsIncluded);
    }
    let frame_sanitized =
        password_controls_redacted && password_mask_regions.len() == password_controls as usize;
    if !frame_sanitized {
        upload_block_reasons.push(UploadBlockReason::PasswordMaskIncomplete);
    }

    SafetyAssessment {
        scene,
        blocked: !upload_block_reasons.is_empty(),
        frame_sanitized,
        password_mask_regions,
        upload_block_reasons,
    }
}

fn compact_bgra_as_rgba(
    pixels: &[u8],
    row_pitch: u32,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, String> {
    let compact_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "捕获帧尺寸超出可处理范围。".to_string())?;
    let row_bytes = width as usize * 4;
    let row_pitch = row_pitch as usize;
    if row_pitch < row_bytes || pixels.len() < row_pitch.saturating_mul(height as usize) {
        return Err("捕获帧像素布局无效。".to_string());
    }

    let mut rgba = Vec::with_capacity(compact_len);
    for y in 0..height as usize {
        let row = &pixels[y * row_pitch..y * row_pitch + row_bytes];
        for bgra in row.chunks_exact(4) {
            rgba.extend_from_slice(&[bgra[2], bgra[1], bgra[0], bgra[3]]);
        }
    }
    Ok(rgba)
}

fn encode_vision_jpeg(frame: &FrameSummary) -> Result<Vec<u8>, String> {
    let image =
        ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(frame.width, frame.height, frame.rgba.clone())
            .ok_or_else(|| "无法构造视觉请求图像。".to_string())?;
    let scale = (MAX_VISION_EDGE as f64 / f64::from(frame.width.max(frame.height))).min(1.0);
    let target_width = (f64::from(frame.width) * scale).round().max(1.0) as u32;
    let target_height = (f64::from(frame.height) * scale).round().max(1.0) as u32;
    let image = if target_width == frame.width && target_height == frame.height {
        image
    } else {
        image::imageops::resize(&image, target_width, target_height, FilterType::Triangle)
    };
    let mut rgb = Vec::with_capacity(target_width as usize * target_height as usize * 3);
    for pixel in image.pixels() {
        rgb.extend_from_slice(&pixel.0[..3]);
    }
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, VISION_JPEG_QUALITY)
        .encode(&rgb, target_width, target_height, ExtendedColorType::Rgb8)
        .map_err(|error| format!("无法编码视觉请求图像：{error}"))?;
    Ok(jpeg)
}

fn fingerprint_frame(frame: &FrameSummary) -> Result<FrameFingerprint, String> {
    let image =
        ImageBuffer::<Rgba<u8>, Vec<u8>>::from_raw(frame.width, frame.height, frame.rgba.clone())
            .ok_or_else(|| "无法构造本地差异检测图像。".to_string())?;
    let sample = image::imageops::resize(&image, 9, 8, FilterType::Triangle);
    let mut fingerprint = 0_u64;
    for y in 0..8 {
        for x in 0..8 {
            let left = sample.get_pixel(x, y).0;
            let right = sample.get_pixel(x + 1, y).0;
            let left_luma =
                u32::from(left[0]) * 299 + u32::from(left[1]) * 587 + u32::from(left[2]) * 114;
            let right_luma =
                u32::from(right[0]) * 299 + u32::from(right[1]) * 587 + u32::from(right[2]) * 114;
            if left_luma > right_luma {
                fingerprint |= 1 << (y * 8 + x);
            }
        }
    }
    Ok(FrameFingerprint(fingerprint))
}

fn map_password_bounds_to_frame(
    bounds: &[ScreenRect],
    window: WindowRect,
    frame_width: u32,
    frame_height: u32,
) -> Vec<FrameRect> {
    let window_width = f64::from(window.right - window.left);
    let window_height = f64::from(window.bottom - window.top);
    if window_width <= 0.0 || window_height <= 0.0 || frame_width == 0 || frame_height == 0 {
        return Vec::new();
    }

    let scale_x = f64::from(frame_width) / window_width;
    let scale_y = f64::from(frame_height) / window_height;
    bounds
        .iter()
        .filter_map(|rect| {
            let left = (f64::from(rect.left - window.left) * scale_x)
                .floor()
                .clamp(0.0, f64::from(frame_width)) as u32;
            let top = (f64::from(rect.top - window.top) * scale_y)
                .floor()
                .clamp(0.0, f64::from(frame_height)) as u32;
            let right = (f64::from(rect.right - window.left) * scale_x)
                .ceil()
                .clamp(0.0, f64::from(frame_width)) as u32;
            let bottom = (f64::from(rect.bottom - window.top) * scale_y)
                .ceil()
                .clamp(0.0, f64::from(frame_height)) as u32;
            (right > left && bottom > top).then_some(FrameRect {
                left,
                top,
                right,
                bottom,
            })
        })
        .collect()
}

fn mask_bgra_regions(buffer: &mut [u8], row_pitch: u32, regions: &[FrameRect]) {
    let row_pitch = row_pitch as usize;
    for region in regions {
        for y in region.top..region.bottom {
            let start = y as usize * row_pitch + region.left as usize * 4;
            let end = y as usize * row_pitch + region.right as usize * 4;
            if let Some(row) = buffer.get_mut(start..end) {
                for pixel in row.chunks_exact_mut(4) {
                    pixel.copy_from_slice(&[0, 0, 0, 255]);
                }
            }
        }
    }
}

fn should_redact_password_control(is_password: bool) -> bool {
    is_password
}

#[cfg(test)]
mod tests {
    use super::{
        assess_safety, classify_application, compact_bgra_as_rgba, fingerprint_frame,
        is_uncapturable_window_error, map_password_bounds_to_frame, mask_bgra_regions,
        should_redact_password_control, FrameRect, FrameSummary, ScreenRect, SensitiveScene,
        UploadBlockReason, WindowRect,
    };

    #[test]
    fn password_control_is_redacted_before_other_properties_are_read() {
        assert!(should_redact_password_control(true));
        assert!(!should_redact_password_control(false));
    }

    #[test]
    fn graphics_capture_item_conversion_failure_skips_the_candidate() {
        assert!(is_uncapturable_window_error(
            "无法启动窗口捕获：Failed to convert item to `GraphicsCaptureItem`",
        ));
        assert!(!is_uncapturable_window_error("等待窗口内存帧超时。"));
    }

    #[test]
    fn sensitive_application_categories_do_not_depend_on_window_text() {
        assert_eq!(
            classify_application(r"C:\Program Files\KeePassXC\KeePassXC.exe"),
            SensitiveScene::Credentials
        );
        assert_eq!(
            classify_application("Telegram.exe"),
            SensitiveScene::PrivateMessaging
        );
        assert_eq!(classify_application("code.exe"), SensitiveScene::Standard);
    }

    #[test]
    fn sensitive_and_unreliable_frames_are_blocked() {
        let sensitive = assess_safety(true, SensitiveScene::Payment, true, 0, true, Vec::new());
        assert!(sensitive.blocked);
        assert!(sensitive
            .upload_block_reasons
            .contains(&UploadBlockReason::SensitiveApplication));

        let fallback = assess_safety(true, SensitiveScene::Standard, false, 0, true, Vec::new());
        assert!(fallback.blocked);
        assert!(fallback
            .upload_block_reasons
            .contains(&UploadBlockReason::SecondaryWindowsIncluded));

        let incomplete_mask =
            assess_safety(true, SensitiveScene::Standard, true, 1, true, Vec::new());
        assert!(!incomplete_mask.frame_sanitized);
        assert!(incomplete_mask
            .upload_block_reasons
            .contains(&UploadBlockReason::PasswordMaskIncomplete));

        let unavailable_uia =
            assess_safety(true, SensitiveScene::Standard, true, 0, false, Vec::new());
        assert!(!unavailable_uia.frame_sanitized);
        assert!(unavailable_uia
            .upload_block_reasons
            .contains(&UploadBlockReason::PasswordMaskIncomplete));
    }

    #[test]
    fn disconnected_provider_keeps_an_otherwise_safe_frame_local() {
        let assessment = assess_safety(false, SensitiveScene::Standard, true, 0, true, Vec::new());

        assert!(assessment.blocked);
        assert_eq!(
            assessment.upload_block_reasons,
            vec![UploadBlockReason::VisualProviderNotConnected]
        );
    }

    #[test]
    fn compact_pixel_copy_removes_pitch_and_converts_bgra() {
        let pixels = [1, 2, 3, 255, 4, 5, 6, 128, 9, 9, 9, 9];
        let rgba = compact_bgra_as_rgba(&pixels, 12, 2, 1).expect("compact frame");

        assert_eq!(rgba, vec![3, 2, 1, 255, 6, 5, 4, 128]);
    }

    #[test]
    fn perceptual_fingerprint_is_stable_and_detects_large_layout_changes() {
        let horizontal = FrameSummary {
            width: 9,
            height: 8,
            rgba: (0..8)
                .flat_map(|_| {
                    (0..9).flat_map(|x| {
                        let value = (x * 28) as u8;
                        [value, value, value, 255]
                    })
                })
                .collect(),
            password_mask_regions: Vec::new(),
        };
        let reversed = FrameSummary {
            rgba: horizontal
                .rgba
                .chunks_exact(9 * 4)
                .flat_map(|row| row.chunks_exact(4).rev().flatten().copied())
                .collect(),
            ..horizontal.clone()
        };

        let first = fingerprint_frame(&horizontal).expect("fingerprint frame");
        let same = fingerprint_frame(&horizontal).expect("fingerprint same frame");
        let changed = fingerprint_frame(&reversed).expect("fingerprint changed frame");

        assert_eq!(first.hamming_distance(same), 0);
        assert!(first.hamming_distance(changed) >= 8);
    }

    #[test]
    fn password_bounds_are_clipped_and_masked_in_memory() {
        let regions = map_password_bounds_to_frame(
            &[ScreenRect {
                left: 110,
                top: 220,
                right: 130,
                bottom: 240,
            }],
            WindowRect {
                left: 100,
                top: 200,
                right: 140,
                bottom: 240,
            },
            4,
            4,
        );
        assert_eq!(
            regions,
            vec![FrameRect {
                left: 1,
                top: 2,
                right: 3,
                bottom: 4,
            }]
        );

        let mut pixels = vec![17; 4 * 4 * 4];
        mask_bgra_regions(&mut pixels, 16, &regions);
        assert_eq!(&pixels[36..40], &[0, 0, 0, 255]);
        assert_eq!(&pixels[44..48], &[17, 17, 17, 17]);
    }
}
