#[path = "../local_model_protocol.rs"]
mod local_model_protocol;

use std::ffi::{c_char, c_int, c_void, CStr, CString, OsStr, OsString};
use std::io::{self, Read, Write};
use std::mem;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CUDA_MIN_FREE_MEMORY_MIB: u32 = 1_536;
const GREEDY_SAMPLING: c_int = 0;
const DEFAULT_LANGUAGE: &str = "zh";

use local_model_protocol::{MAGIC, MAX_SAMPLES, MIN_SAMPLES, SAMPLE_RATE_HZ, VERSION};

#[repr(C)]
#[derive(Clone, Copy)]
struct WhisperGreedyParams {
    best_of: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WhisperBeamSearchParams {
    beam_size: c_int,
    patience: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WhisperVadParams {
    threshold: f32,
    min_speech_duration_ms: c_int,
    min_silence_duration_ms: c_int,
    max_speech_duration_s: f32,
    speech_pad_ms: c_int,
    samples_overlap: f32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct WhisperFullParams {
    strategy: c_int,
    n_threads: c_int,
    n_max_text_ctx: c_int,
    offset_ms: c_int,
    duration_ms: c_int,
    translate: bool,
    no_context: bool,
    no_timestamps: bool,
    single_segment: bool,
    print_special: bool,
    print_progress: bool,
    print_realtime: bool,
    print_timestamps: bool,
    token_timestamps: bool,
    thold_pt: f32,
    thold_ptsum: f32,
    max_len: c_int,
    split_on_word: bool,
    max_tokens: c_int,
    debug_mode: bool,
    audio_ctx: c_int,
    tdrz_enable: bool,
    suppress_regex: *const c_char,
    initial_prompt: *const c_char,
    carry_initial_prompt: bool,
    prompt_tokens: *const c_int,
    prompt_n_tokens: c_int,
    language: *const c_char,
    detect_language: bool,
    suppress_blank: bool,
    suppress_nst: bool,
    temperature: f32,
    max_initial_ts: f32,
    length_penalty: f32,
    temperature_inc: f32,
    entropy_thold: f32,
    logprob_thold: f32,
    no_speech_thold: f32,
    greedy: WhisperGreedyParams,
    beam_search: WhisperBeamSearchParams,
    new_segment_callback: *mut c_void,
    new_segment_callback_user_data: *mut c_void,
    progress_callback: *mut c_void,
    progress_callback_user_data: *mut c_void,
    encoder_begin_callback: *mut c_void,
    encoder_begin_callback_user_data: *mut c_void,
    abort_callback: *mut c_void,
    abort_callback_user_data: *mut c_void,
    logits_filter_callback: *mut c_void,
    logits_filter_callback_user_data: *mut c_void,
    grammar_rules: *const *const c_void,
    n_grammar_rules: usize,
    i_start_rule: usize,
    grammar_penalty: f32,
    vad: bool,
    vad_model_path: *const c_char,
    vad_params: WhisperVadParams,
}

type WhisperInitFromFile = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type WhisperFree = unsafe extern "C" fn(*mut c_void);
type WhisperFreeParams = unsafe extern "C" fn(*mut WhisperFullParams);
type WhisperFullDefaultParamsByRef = unsafe extern "C" fn(c_int) -> *mut WhisperFullParams;
type WhisperFull = unsafe extern "C" fn(*mut c_void, WhisperFullParams, *const f32, c_int) -> c_int;
type WhisperFullSegments = unsafe extern "C" fn(*mut c_void) -> c_int;
type WhisperFullSegmentText = unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char;
type GgmlBackendLoadAllFromPath = unsafe extern "C" fn(*const c_char);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(file_name: *const u16) -> isize;
    fn FreeLibrary(module: isize) -> i32;
    fn GetProcAddress(module: isize, procedure_name: *const u8) -> *const c_void;
    fn GetModuleHandleW(module_name: *const u16) -> isize;
    fn SetDllDirectoryW(path_name: *const u16) -> i32;
}

struct WhisperApi {
    module: isize,
    init_from_file: WhisperInitFromFile,
    free: WhisperFree,
    free_params: WhisperFreeParams,
    full_default_params: WhisperFullDefaultParamsByRef,
    full: WhisperFull,
    full_segments: WhisperFullSegments,
    full_segment_text: WhisperFullSegmentText,
}

struct BackendRegistry {
    module: isize,
    cuda_loaded: bool,
}

impl BackendRegistry {
    fn load(directory: &Path) -> Result<Self, String> {
        let directory_wide = wide_null(directory.as_os_str());
        unsafe {
            if SetDllDirectoryW(directory_wide.as_ptr()) == 0 {
                return Err("无法配置 GGML DLL 搜索路径。".to_string());
            }
        }
        let library_path = directory.join("ggml.dll");
        let library_wide = wide_null(library_path.as_os_str());
        let module = unsafe { LoadLibraryW(library_wide.as_ptr()) };
        if module == 0 {
            unsafe {
                SetDllDirectoryW(std::ptr::null());
            }
            return Err("无法加载 GGML 后端注册器。".to_string());
        }
        let directory = CString::new(directory.to_string_lossy().as_bytes())
            .map_err(|_| "Whisper 运行库路径无效。".to_string())?;
        unsafe {
            let load_all: GgmlBackendLoadAllFromPath =
                load_symbol(module, b"ggml_backend_load_all_from_path\0")?;
            load_all(directory.as_ptr());
        }
        let cuda_library = wide_null(OsStr::new("ggml-cuda.dll"));
        let cuda_loaded = unsafe { GetModuleHandleW(cuda_library.as_ptr()) != 0 };
        unsafe {
            SetDllDirectoryW(std::ptr::null());
        }
        Ok(Self {
            module,
            cuda_loaded,
        })
    }
}

impl Drop for BackendRegistry {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.module);
        }
    }
}

impl WhisperApi {
    fn load(directory: &Path) -> Result<Self, String> {
        let directory_wide = wide_null(directory.as_os_str());
        // The worker owns this process, so changing the DLL search path cannot affect the UI process.
        unsafe {
            if SetDllDirectoryW(directory_wide.as_ptr()) == 0 {
                return Err("无法配置 Whisper DLL 搜索路径。".to_string());
            }
        }
        let library_path = directory.join("whisper.dll");
        let library_wide = wide_null(library_path.as_os_str());
        let module = unsafe { LoadLibraryW(library_wide.as_ptr()) };
        unsafe {
            SetDllDirectoryW(std::ptr::null());
        }
        if module == 0 {
            return Err("无法加载 Whisper 运行库。".to_string());
        }

        unsafe {
            Ok(Self {
                module,
                init_from_file: load_symbol(module, b"whisper_init_from_file\0")?,
                free: load_symbol(module, b"whisper_free\0")?,
                free_params: load_symbol(module, b"whisper_free_params\0")?,
                full_default_params: load_symbol(module, b"whisper_full_default_params_by_ref\0")?,
                full: load_symbol(module, b"whisper_full\0")?,
                full_segments: load_symbol(module, b"whisper_full_n_segments\0")?,
                full_segment_text: load_symbol(module, b"whisper_full_get_segment_text\0")?,
            })
        }
    }
}

impl Drop for WhisperApi {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.module);
        }
    }
}

unsafe fn load_symbol<T: Copy>(module: isize, name: &[u8]) -> Result<T, String> {
    let symbol = unsafe { GetProcAddress(module, name.as_ptr()) };
    if symbol.is_null() {
        return Err("Whisper 运行库版本不兼容。".to_string());
    }
    Ok(unsafe { mem::transmute_copy(&symbol) })
}

fn wide_null(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(Some(0)).collect()
}

fn main() {
    let result = run();
    let payload = match result {
        Ok((content, backend)) => serde_json::json!({ "content": content, "backend": backend }),
        Err(error) => serde_json::json!({ "error": error }),
    };
    let _ = writeln!(io::stdout(), "{payload}");
}

fn run() -> Result<(String, &'static str), String> {
    let arguments = std::env::args_os().skip(1).collect::<Vec<_>>();
    let model_root = parse_model_root_argument(&arguments)?;
    let backend = parse_backend_argument(&arguments)?;
    let language = parse_language_argument(&arguments)?;
    let samples = read_worker_request(io::stdin().lock())?;
    let samples = samples
        .into_iter()
        .map(|sample| sample as f32 / i16::MAX as f32)
        .collect::<Vec<_>>();

    if backend != "cpu" && cuda_is_usable(&model_root) {
        let cuda_directory = model_root.join("whisper-cuda").join("Release");
        if let Ok((content, cuda_loaded)) =
            transcribe(&cuda_directory, &model_root, &samples, &language)
        {
            return Ok((content, if cuda_loaded { "cuda" } else { "cpu" }));
        }
        if backend == "cuda" {
            return Err("CUDA Whisper 初始化或推理失败。".to_string());
        }
    } else if backend == "cuda" {
        return Err("CUDA 不可用或可用显存不足 1.5 GiB。".to_string());
    }

    let cpu_directory = model_root.join("whisper").join("Release");
    transcribe(&cpu_directory, &model_root, &samples, &language)
        .map(|(content, _)| (content, "cpu"))
}

fn parse_model_root_argument(arguments: &[OsString]) -> Result<PathBuf, String> {
    let mut values = arguments.iter();
    while let Some(argument) = values.next() {
        if argument == "--model-root" {
            return values
                .next()
                .map(PathBuf::from)
                .ok_or_else(|| "--model-root 缺少目录。".to_string());
        }
    }
    Err("缺少 --model-root。".to_string())
}

fn parse_backend_argument(arguments: &[OsString]) -> Result<String, String> {
    let mut values = arguments.iter();
    while let Some(argument) = values.next() {
        if argument == "--backend" {
            let backend = values
                .next()
                .ok_or_else(|| "--backend 缺少值。".to_string())?
                .to_string_lossy()
                .to_ascii_lowercase();
            return match backend.as_str() {
                "auto" | "cuda" | "cpu" => Ok(backend),
                _ => Err("--backend 只能是 auto、cuda 或 cpu。".to_string()),
            };
        }
    }
    Ok("auto".to_string())
}

fn parse_language_argument(arguments: &[OsString]) -> Result<String, String> {
    let mut values = arguments.iter();
    while let Some(argument) = values.next() {
        if argument == "--language" {
            let language = values
                .next()
                .ok_or_else(|| "--language 缺少值。".to_string())?
                .to_string_lossy()
                .to_ascii_lowercase();
            return match language.as_str() {
                "zh" | "auto" => Ok(language),
                _ => Err("--language 只能是 zh 或 auto。".to_string()),
            };
        }
    }
    Ok(DEFAULT_LANGUAGE.to_string())
}

fn read_worker_request(mut input: impl Read) -> Result<Vec<i16>, String> {
    let mut magic = [0_u8; 4];
    input
        .read_exact(&mut magic)
        .map_err(|_| "本地语音请求不完整。".to_string())?;
    if magic != MAGIC {
        return Err("本地语音请求协议不匹配。".to_string());
    }

    let version = read_u16(&mut input)?;
    if version != VERSION {
        return Err("本地语音请求版本不匹配。".to_string());
    }
    if read_u32(&mut input)? != SAMPLE_RATE_HZ {
        return Err("本地语音采样率不受支持。".to_string());
    }
    let sample_count = read_u32(&mut input)? as usize;
    if !(MIN_SAMPLES..=MAX_SAMPLES).contains(&sample_count) {
        return Err("本地语音样本数量不在允许范围内。".to_string());
    }

    let mut bytes = vec![0_u8; sample_count * 2];
    input
        .read_exact(&mut bytes)
        .map_err(|_| "本地语音数据不完整。".to_string())?;
    Ok(bytes
        .chunks_exact(2)
        .map(|chunk| i16::from_le_bytes([chunk[0], chunk[1]]))
        .collect())
}

fn read_u16(input: &mut impl Read) -> Result<u16, String> {
    let mut bytes = [0_u8; 2];
    input
        .read_exact(&mut bytes)
        .map_err(|_| "本地语音请求不完整。".to_string())?;
    Ok(u16::from_le_bytes(bytes))
}

fn read_u32(input: &mut impl Read) -> Result<u32, String> {
    let mut bytes = [0_u8; 4];
    input
        .read_exact(&mut bytes)
        .map_err(|_| "本地语音请求不完整。".to_string())?;
    Ok(u32::from_le_bytes(bytes))
}

fn cuda_is_usable(model_root: &Path) -> bool {
    if !model_root
        .join("whisper-cuda")
        .join("Release")
        .join("whisper.dll")
        .is_file()
    {
        return false;
    }

    let Ok(output) = Command::new("nvidia-smi")
        .args(["--query-gpu=memory.free", "--format=csv,noheader,nounits"])
        .output()
    else {
        return false;
    };
    if !output.status.success() {
        return false;
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok())
        .any(|free_mib| free_mib >= CUDA_MIN_FREE_MEMORY_MIB)
}

fn transcribe(
    directory: &Path,
    model_root: &Path,
    samples: &[f32],
    recognition_language: &str,
) -> Result<(String, bool), String> {
    let backends = BackendRegistry::load(directory)?;
    let api = WhisperApi::load(directory)?;
    let model_path = model_root
        .join("whisper")
        .join("ggml-large-v3-turbo-q5_0.bin");
    let model_path = CString::new(model_path.to_string_lossy().as_bytes())
        .map_err(|_| "Whisper 模型路径无效。".to_string())?;
    let language =
        CString::new(recognition_language).map_err(|_| "Whisper 识别语言参数无效。".to_string())?;

    unsafe {
        let context = (api.init_from_file)(model_path.as_ptr());
        if context.is_null() {
            return Err("Whisper 无法载入模型。".to_string());
        }
        let params = (api.full_default_params)(GREEDY_SAMPLING);
        if params.is_null() {
            (api.free)(context);
            return Err("Whisper 无法创建转写参数。".to_string());
        }
        (*params).n_threads = 8;
        (*params).no_timestamps = true;
        (*params).print_progress = false;
        (*params).print_realtime = false;
        (*params).print_timestamps = false;
        (*params).language = language.as_ptr();
        (*params).suppress_nst = true;

        let status = (api.full)(context, *params, samples.as_ptr(), samples.len() as c_int);
        if status != 0 {
            (api.free_params)(params);
            (api.free)(context);
            return Err("Whisper 推理未能完成。".to_string());
        }
        let segment_count = (api.full_segments)(context);
        let mut text = String::new();
        for index in 0..segment_count {
            let segment = (api.full_segment_text)(context, index);
            if !segment.is_null() {
                text.push_str(&CStr::from_ptr(segment).to_string_lossy());
            }
        }
        (api.free_params)(params);
        (api.free)(context);
        Ok((text.trim().to_string(), backends.cuda_loaded))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_protocol_reads_valid_pcm() {
        let expected = vec![7_i16; MIN_SAMPLES];
        let mut request = Vec::new();
        request.extend_from_slice(&MAGIC);
        request.extend_from_slice(&VERSION.to_le_bytes());
        request.extend_from_slice(&SAMPLE_RATE_HZ.to_le_bytes());
        request.extend_from_slice(&(expected.len() as u32).to_le_bytes());
        for sample in &expected {
            request.extend_from_slice(&sample.to_le_bytes());
        }
        assert_eq!(
            read_worker_request(request.as_slice()).expect("request"),
            expected
        );
    }

    #[test]
    fn worker_arguments_are_explicit() {
        let arguments = vec![
            OsString::from("--model-root"),
            OsString::from("F:\\models"),
            OsString::from("--backend"),
            OsString::from("cuda"),
            OsString::from("--language"),
            OsString::from("auto"),
        ];
        assert_eq!(
            parse_model_root_argument(&arguments).expect("model root"),
            PathBuf::from("F:\\models")
        );
        assert_eq!(parse_backend_argument(&arguments).expect("backend"), "cuda");
        assert_eq!(
            parse_language_argument(&arguments).expect("language"),
            "auto"
        );
        assert!(
            parse_language_argument(&[OsString::from("--language"), OsString::from("en"),])
                .is_err()
        );
    }
}
