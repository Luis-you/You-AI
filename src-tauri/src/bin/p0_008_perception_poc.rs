use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::mpsc::{self, SyncSender},
    time::Duration,
};
use windows::Win32::{
    Foundation::HWND,
    Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO},
    System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
    UI::{
        Accessibility::{CUIAutomation, IUIAutomation, TreeScope_Subtree},
        HiDpi::{GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2},
    },
};
use windows_capture::{
    capture::{Context, GraphicsCaptureApiHandler},
    frame::Frame,
    graphics_capture_api::InternalCaptureControl,
    monitor::Monitor,
    settings::{
        ColorFormat, CursorCaptureSettings, DirtyRegionSettings, DrawBorderSettings, MinimumUpdateIntervalSettings,
        SecondaryWindowSettings, Settings,
    },
    window::Window,
};

const FRAME_TIMEOUT: Duration = Duration::from_secs(5);

struct MonitorSummary {
    index: usize,
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
    width: u32,
    height: u32,
}

struct FrameSummary {
    width: u32,
    height: u32,
    byte_count: usize,
    non_zero_byte_count: usize,
}

struct UiaSummary {
    total_nodes: u32,
    non_password_nodes_with_bounds: u32,
    password_controls: u32,
    password_controls_redacted: bool,
    non_password_control_type_counts: BTreeMap<i32, u32>,
}

struct OneFrameCapture {
    sender: SyncSender<Result<FrameSummary, String>>,
}

impl GraphicsCaptureApiHandler for OneFrameCapture {
    type Flags = SyncSender<Result<FrameSummary, String>>;
    type Error = String;

    fn new(ctx: Context<Self::Flags>) -> Result<Self, Self::Error> {
        Ok(Self { sender: ctx.flags })
    }

    fn on_frame_arrived(
        &mut self,
        frame: &mut Frame,
        capture_control: InternalCaptureControl,
    ) -> Result<(), Self::Error> {
        let summary = frame.buffer().map_err(|error| error.to_string()).map(|mut buffer| {
            // The screenshot buffer never leaves this callback and is not copied or persisted.
            let width = buffer.width();
            let height = buffer.height();
            let raw_buffer = buffer.as_raw_buffer();
            FrameSummary {
                width,
                height,
                byte_count: raw_buffer.len(),
                non_zero_byte_count: raw_buffer.iter().filter(|byte| **byte != 0).count(),
            }
        });

        let _ = self.sender.send(summary);
        capture_control.stop();
        Ok(())
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("p0_008_status=failed");
        eprintln!("p0_008_error={error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    // Monitor geometry must be read in physical pixels before any user32 window query.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }
        .map_err(|error| format!("unable to enable per-monitor DPI awareness: {error}"))?;

    let window = requested_or_foreground_window()?;
    let hwnd = HWND(window.as_raw_hwnd());
    let window_rect = window.rect().map_err(|error| error.to_string())?;
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        return Err("GetDpiForWindow returned zero".to_string());
    }

    let monitors = enumerate_monitors()?;
    let (frame, secondary_windows_excluded) = capture_one_frame(window)?;
    let uia = summarize_uia(hwnd)?;

    if monitors.is_empty() || frame.width == 0 || frame.height == 0 || frame.byte_count == 0 {
        return Err("perception PoC received an incomplete hardware summary".to_string());
    }

    println!("p0_008_monitor_count={}", monitors.len());
    for monitor in monitors {
        println!(
            "p0_008_monitor_{}=rect:{},{},{},{};resolution:{}x{}",
            monitor.index, monitor.left, monitor.top, monitor.right, monitor.bottom, monitor.width, monitor.height
        );
    }
    println!(
        "p0_008_window_rect={},{},{},{}",
        window_rect.left, window_rect.top, window_rect.right, window_rect.bottom
    );
    println!("p0_008_window_dpi={dpi}");
    println!(
        "p0_008_frame=width:{};height:{};bytes:{};non_zero_bytes:{};secondary_windows_excluded:{}",
        frame.width, frame.height, frame.byte_count, frame.non_zero_byte_count, secondary_windows_excluded
    );
    println!("p0_008_uia_total_nodes={}", uia.total_nodes);
    println!(
        "p0_008_uia_non_password_nodes_with_bounds={}",
        uia.non_password_nodes_with_bounds
    );
    println!("p0_008_uia_password_controls={}", uia.password_controls);
    println!(
        "p0_008_uia_password_controls_redacted={}",
        uia.password_controls_redacted
    );
    println!(
        "p0_008_uia_non_password_control_type_counts={}",
        uia.non_password_control_type_counts
            .iter()
            .map(|(control_type, count)| format!("{control_type}:{count}"))
            .collect::<Vec<_>>()
            .join(",")
    );
    println!("p0_008_status=passed");
    Ok(())
}

fn requested_or_foreground_window() -> Result<Window, String> {
    let mut arguments = std::env::args().skip(1);
    let Some(first_argument) = arguments.next() else {
        return Window::foreground().map_err(|error| error.to_string());
    };

    if first_argument != "--hwnd" {
        return Err("usage: p0_008_perception_poc [--hwnd hexadecimal-handle]".to_string());
    }
    let Some(handle) = arguments.next() else {
        return Err("--hwnd requires a hexadecimal handle".to_string());
    };
    if arguments.next().is_some() {
        return Err("usage: p0_008_perception_poc [--hwnd hexadecimal-handle]".to_string());
    }

    let handle = handle.trim_start_matches("0x");
    let raw_handle = usize::from_str_radix(handle, 16).map_err(|_| "invalid hexadecimal window handle".to_string())?;
    Ok(Window::from_raw_hwnd(raw_handle as *mut c_void))
}

fn enumerate_monitors() -> Result<Vec<MonitorSummary>, String> {
    Monitor::enumerate()
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|monitor| {
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let monitor_handle = HMONITOR(monitor.as_raw_hmonitor());
            if unsafe { !GetMonitorInfoW(monitor_handle, (&raw mut info).cast()).as_bool() } {
                return Err("GetMonitorInfoW failed".to_string());
            }

            Ok(MonitorSummary {
                index: monitor.index().map_err(|error| error.to_string())?,
                left: info.rcMonitor.left,
                top: info.rcMonitor.top,
                right: info.rcMonitor.right,
                bottom: info.rcMonitor.bottom,
                width: monitor.width().map_err(|error| error.to_string())?,
                height: monitor.height().map_err(|error| error.to_string())?,
            })
        })
        .collect()
}

fn capture_one_frame(window: Window) -> Result<(FrameSummary, bool), String> {
    match capture_one_frame_with_secondary_window_setting(window, SecondaryWindowSettings::Exclude) {
        Ok(frame) => Ok((frame, true)),
        Err(error) if error.contains("secondary windows is not supported") => {
            capture_one_frame_with_secondary_window_setting(window, SecondaryWindowSettings::Default)
                .map(|frame| (frame, false))
        }
        Err(error) => Err(error),
    }
}

fn capture_one_frame_with_secondary_window_setting(
    window: Window,
    secondary_window_setting: SecondaryWindowSettings,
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
        sender,
    );
    let capture = OneFrameCapture::start_free_threaded(settings).map_err(|error| error.to_string())?;
    let summary = receiver
        .recv_timeout(FRAME_TIMEOUT)
        .map_err(|_| "timed out waiting for the in-memory capture frame".to_string())?;
    capture.stop().map_err(|error| error.to_string())?;
    summary
}

fn summarize_uia(hwnd: HWND) -> Result<UiaSummary, String> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok() }.map_err(|error| error.to_string())?;
    let result = (|| unsafe {
        let automation: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
        let root = automation.ElementFromHandle(hwnd)?;
        let condition = automation.CreateTrueCondition()?;
        let nodes = root.FindAll(TreeScope_Subtree, &condition)?;
        let total_nodes = nodes.Length()?;
        let mut summary = UiaSummary {
            // UI Automation specifies that an element array length is non-negative.
            total_nodes: total_nodes as u32,
            non_password_nodes_with_bounds: 0,
            password_controls: 0,
            password_controls_redacted: true,
            non_password_control_type_counts: BTreeMap::new(),
        };

        for index in 0..total_nodes {
            let element = nodes.GetElement(index)?;
            if should_redact_password_control(element.CurrentIsPassword()?.as_bool()) {
                summary.password_controls += 1;
                continue;
            }

            // Do not read UIA name, value, help text, or automation ID: all can contain user content.
            let control_type = element.CurrentControlType()?.0;
            *summary
                .non_password_control_type_counts
                .entry(control_type)
                .or_insert(0) += 1;
            let bounds = element.CurrentBoundingRectangle()?;
            if bounds.right > bounds.left && bounds.bottom > bounds.top {
                summary.non_password_nodes_with_bounds += 1;
            }
        }

        Ok::<_, windows::core::Error>(summary)
    })();
    unsafe { CoUninitialize() };
    result.map_err(|error| error.to_string())
}

fn should_redact_password_control(is_password: bool) -> bool {
    is_password
}

#[cfg(test)]
fn logical_to_physical_coordinate(logical_coordinate: i32, dpi: u32) -> i32 {
    ((i64::from(logical_coordinate) * i64::from(dpi)) / 96) as i32
}

#[cfg(test)]
mod tests {
    use super::{logical_to_physical_coordinate, should_redact_password_control};

    #[test]
    fn password_control_is_redacted() {
        assert!(should_redact_password_control(true));
        assert!(!should_redact_password_control(false));
    }

    #[test]
    fn dpi_conversion_preserves_negative_multi_monitor_coordinates() {
        assert_eq!(logical_to_physical_coordinate(-960, 144), -1440);
        assert_eq!(logical_to_physical_coordinate(120, 120), 150);
    }
}
