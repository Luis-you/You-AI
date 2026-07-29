use crate::agent_policy::AgentOperation;
use serde_json::{json, Value};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use crate::provider::chat::{ChatToolDefinition, ChatToolFunctionDefinition};

const MAX_TEXT_FILE_BYTES: u64 = 512 * 1024;
const MAX_TERMINAL_COMMAND_CHARS: usize = 8_000;
const MAX_TERMINAL_OUTPUT_BYTES: usize = 96 * 1024;
const MAX_TERMINAL_TIMEOUT_SECONDS: u64 = 60;
const MAX_SEARCH_QUERY_CHARS: usize = 300;
const MAX_SEARCH_RESULTS: usize = 6;
const MAX_DIRECTORY_ENTRIES: usize = 200;
const MAX_TEXT_SEARCH_FILES: usize = 2_000;
const MAX_TEXT_SEARCH_MATCHES: usize = 200;

pub(crate) struct ToolExecution {
    pub(crate) activity: String,
    pub(crate) result: String,
}

pub(crate) struct ToolRequest {
    pub(crate) operation: AgentOperation,
    pub(crate) detail: String,
}

pub(crate) enum FallbackAction {
    Reply(String),
    Tool(FallbackToolCall),
}

pub(crate) struct FallbackToolCall {
    pub(crate) name: String,
    pub(crate) arguments: String,
}

pub(crate) fn fallback_instruction() -> &'static str {
    "此服务不支持原生工具调用。若需要列目录、搜索或读写文件、运行终端或搜索网页，只输出一个 JSON 对象：{\"action\":\"tool\",\"name\":\"read_text_file、list_directory、search_text_files、write_text_file、run_terminal 或 web_search\",\"arguments\":{...}}。若不需要工具，只输出 {\"action\":\"reply\",\"content\":\"回复\"}。不要使用 Markdown 或额外文字。"
}

pub(crate) fn parse_fallback(content: &str) -> Result<FallbackAction, String> {
    let start = content
        .find('{')
        .ok_or_else(|| "模型没有返回 JSON 工具动作。".to_string())?;
    let value: Value = serde_json::from_str(&content[start..])
        .map_err(|_| "模型返回的工具 JSON 无效。".to_string())?;
    match value.get("action").and_then(Value::as_str) {
        Some("reply") => {
            let content = value
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| "回复动作缺少内容。".to_string())?;
            Ok(FallbackAction::Reply(content.to_string()))
        }
        Some("tool") => {
            let name = value
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| "工具动作缺少名称。".to_string())?;
            let arguments = value.get("arguments").cloned().unwrap_or_else(|| json!({}));
            Ok(FallbackAction::Tool(FallbackToolCall {
                name: name.to_string(),
                arguments: arguments.to_string(),
            }))
        }
        _ => Err("模型返回了未知工具动作。".to_string()),
    }
}

pub(crate) fn definitions() -> Vec<ChatToolDefinition> {
    vec![
        definition(
            "read_text_file",
            "读取一个 UTF-8 文本文件。仅在用户要求查看本机文件时使用。",
            json!({"type":"object","properties":{"path":{"type":"string","description":"Windows 绝对路径"}},"required":["path"],"additionalProperties":false}),
        ),
        definition(
            "list_directory",
            "列出一个本机目录中的文件和子目录。仅在需要了解文件结构时使用。",
            json!({"type":"object","properties":{"path":{"type":"string","description":"Windows 绝对目录路径"}},"required":["path"],"additionalProperties":false}),
        ),
        definition(
            "search_text_files",
            "在一个目录树的 UTF-8 文本文件中搜索文本。仅在用户要求查找本机代码或文本时使用。",
            json!({"type":"object","properties":{"path":{"type":"string","description":"Windows 绝对目录路径"},"query":{"type":"string","description":"要查找的文本"}},"required":["path","query"],"additionalProperties":false}),
        ),
        definition(
            "write_text_file",
            "创建或覆盖一个 UTF-8 文本文件。仅在用户明确要求写入本机文件时使用。",
            json!({"type":"object","properties":{"path":{"type":"string","description":"Windows 绝对路径"},"content":{"type":"string"},"overwrite":{"type":"boolean"}},"required":["path","content"],"additionalProperties":false}),
        ),
        definition(
            "run_terminal",
            "在本机运行一条 PowerShell 命令。只在用户明确要求执行命令、开发、诊断或自动化任务时使用。",
            json!({"type":"object","properties":{"command":{"type":"string","description":"要执行的 PowerShell 命令"},"cwd":{"type":"string","description":"可选：命令工作目录，Windows 绝对路径"},"timeout_seconds":{"type":"integer","minimum":1,"maximum":60,"description":"可选：超时秒数"}},"required":["command"],"additionalProperties":false}),
        ),
        definition(
            "web_search",
            "搜索公开网页信息。只在用户需要实时信息、新闻、天气、价格、资料或明确要求联网搜索时使用。",
            json!({"type":"object","properties":{"query":{"type":"string","description":"搜索关键词"}},"required":["query"],"additionalProperties":false}),
        ),
    ]
}

fn definition(
    name: &'static str,
    description: &'static str,
    parameters: Value,
) -> ChatToolDefinition {
    ChatToolDefinition {
        kind: "function",
        function: ChatToolFunctionDefinition {
            name,
            description,
            parameters,
        },
    }
}

pub(crate) fn execute(
    name: &str,
    arguments: &str,
    web_search_base_url: &str,
    default_action_directory: Option<&str>,
) -> ToolExecution {
    let arguments = match serde_json::from_str::<Value>(arguments) {
        Ok(Value::Object(arguments)) => arguments,
        _ => return failure("工具参数无效，未执行任何本地操作。"),
    };
    match name {
        "read_text_file" => read_text_file(&arguments),
        "list_directory" => list_directory(&arguments),
        "search_text_files" => search_text_files(&arguments),
        "write_text_file" => write_text_file(&arguments),
        "run_terminal" => run_terminal(&arguments, default_action_directory),
        "web_search" => web_search(&arguments, web_search_base_url),
        _ => failure("模型请求了未启用的工具。"),
    }
}

pub(crate) fn request(name: &str, arguments: &str) -> Result<ToolRequest, String> {
    let arguments = serde_json::from_str::<Value>(arguments)
        .ok()
        .and_then(|value| value.as_object().cloned())
        .ok_or_else(|| "工具参数无效。".to_string())?;
    match name {
        "read_text_file" => Ok(ToolRequest {
            operation: AgentOperation::ReadFile,
            detail: safe_file_path(&arguments)?.display().to_string(),
        }),
        "list_directory" | "search_text_files" => Ok(ToolRequest {
            operation: AgentOperation::ReadFile,
            detail: safe_directory_path(&arguments)?.display().to_string(),
        }),
        "write_text_file" => Ok(ToolRequest {
            operation: AgentOperation::WriteFile,
            detail: safe_file_path(&arguments)?.display().to_string(),
        }),
        "run_terminal" => {
            let command = terminal_command(&arguments)?;
            Ok(ToolRequest {
                operation: AgentOperation::RunCommand,
                detail: command,
            })
        }
        "web_search" => Ok(ToolRequest {
            operation: AgentOperation::NetworkRequest,
            detail: search_query(&arguments)?,
        }),
        _ => Err("模型请求了未启用的工具。".to_string()),
    }
}

fn list_directory(arguments: &serde_json::Map<String, Value>) -> ToolExecution {
    let directory = match safe_directory_path(arguments) {
        Ok(directory) => directory,
        Err(error) => return failure(&error),
    };
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) => return failure(&format!("无法列出目录：{error}")),
    };
    let mut output = Vec::new();
    let mut truncated = false;
    for entry in entries.flatten() {
        if output.len() >= MAX_DIRECTORY_ENTRIES {
            truncated = true;
            break;
        }
        let path = entry.path();
        if should_skip_path(&path) {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        output.push(json!({
            "name": entry.file_name().to_string_lossy(),
            "path": path,
            "kind": if file_type.is_dir() { "directory" } else { "file" },
        }));
    }
    output.sort_by(|left, right| left["name"].as_str().cmp(&right["name"].as_str()));
    ToolExecution {
        activity: format!("列出目录：{}", directory.display()),
        result: json!({"ok":true,"path":directory,"entries":output,"truncated":truncated})
            .to_string(),
    }
}

fn search_text_files(arguments: &serde_json::Map<String, Value>) -> ToolExecution {
    let directory = match safe_directory_path(arguments) {
        Ok(directory) => directory,
        Err(error) => return failure(&error),
    };
    let query = match arguments
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
    {
        Some(query) if !query.is_empty() && query.chars().count() <= 256 => {
            query.to_ascii_lowercase()
        }
        _ => return failure("搜索文本不能为空且不能超过 256 个字符。"),
    };
    let mut matches = Vec::new();
    let mut files_seen = 0;
    search_directory(&directory, &query, &mut files_seen, &mut matches);
    let truncated = files_seen >= MAX_TEXT_SEARCH_FILES || matches.len() >= MAX_TEXT_SEARCH_MATCHES;
    ToolExecution {
        activity: format!("搜索文本：{}", directory.display()),
        result: json!({"ok":true,"path":directory,"query":query,"matches":matches,"truncated":truncated}).to_string(),
    }
}

fn search_directory(
    directory: &Path,
    query: &str,
    files_seen: &mut usize,
    matches: &mut Vec<Value>,
) {
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        if *files_seen >= MAX_TEXT_SEARCH_FILES || matches.len() >= MAX_TEXT_SEARCH_MATCHES {
            return;
        }
        let path = entry.path();
        if should_skip_path(&path) {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            search_directory(&path, query, files_seen, matches);
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        *files_seen += 1;
        let Ok(metadata) = fs::metadata(&path) else {
            continue;
        };
        if metadata.len() > MAX_TEXT_FILE_BYTES {
            continue;
        }
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        for (index, line) in content.lines().enumerate() {
            if line.to_ascii_lowercase().contains(query) {
                matches.push(json!({"path":path,"line":index + 1,"text":line.chars().take(500).collect::<String>()}));
                if matches.len() >= MAX_TEXT_SEARCH_MATCHES {
                    return;
                }
            }
        }
    }
}

fn should_skip_path(path: &Path) -> bool {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    matches!(name, ".git" | ".svn" | "node_modules" | "target") || name.eq_ignore_ascii_case(".env")
}

fn web_search(arguments: &serde_json::Map<String, Value>, base_url: &str) -> ToolExecution {
    let query = match search_query(arguments) {
        Ok(query) => query,
        Err(error) => return failure(&error),
    };
    let base_url = base_url.trim().trim_end_matches('/');
    if base_url.is_empty() {
        return failure("尚未配置网页搜索服务，请在设置 → 行动与权限中填写 SearXNG 地址。");
    }
    let endpoint = format!("{base_url}/search");
    let response = match reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(12))
        .build()
        .and_then(|client| {
            client
                .get(&endpoint)
                .query(&[("q", query.as_str()), ("format", "json")])
                .send()
        }) {
        Ok(response) => response,
        Err(error) => return failure(&format!("网页搜索请求失败：{error}")),
    };
    let response = match response.error_for_status() {
        Ok(response) => response,
        Err(error) => return failure(&format!("网页搜索服务拒绝请求：{error}")),
    };
    let payload = match response.json::<Value>() {
        Ok(payload) => payload,
        Err(error) => return failure(&format!("网页搜索响应无法解析：{error}")),
    };
    let results = payload
        .get("results")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .take(MAX_SEARCH_RESULTS)
                .filter_map(|item| {
                    Some(json!({
                        "title": item.get("title")?.as_str()?.chars().take(240).collect::<String>(),
                        "url": item.get("url")?.as_str()?.chars().take(1_500).collect::<String>(),
                        "content": item.get("content").and_then(Value::as_str).unwrap_or("").chars().take(900).collect::<String>(),
                    }))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    ToolExecution {
        activity: format!("搜索网页：{query}"),
        result: json!({"ok":true,"query":query,"results":results}).to_string(),
    }
}

fn search_query(arguments: &serde_json::Map<String, Value>) -> Result<String, String> {
    let query = arguments
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|query| !query.is_empty())
        .ok_or_else(|| "缺少搜索关键词。".to_string())?;
    if query.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err("搜索关键词不能超过 300 个字符。".to_string());
    }
    Ok(query.to_string())
}

pub(crate) fn rejected(message: impl Into<String>) -> ToolExecution {
    failure(&message.into())
}

fn read_text_file(arguments: &serde_json::Map<String, Value>) -> ToolExecution {
    let path = match safe_file_path(arguments) {
        Ok(path) => path,
        Err(error) => return failure(&error),
    };
    let metadata = match fs::metadata(&path) {
        Ok(metadata) if metadata.is_file() && metadata.len() <= MAX_TEXT_FILE_BYTES => metadata,
        Ok(metadata) if metadata.len() > MAX_TEXT_FILE_BYTES => {
            return failure("文件超过 512 KiB，未读取。")
        }
        Ok(_) => return failure("目标不是可读取的普通文件。"),
        Err(error) => return failure(&format!("无法访问文件：{error}")),
    };
    let content = match fs::read_to_string(&path) {
        Ok(content) => content,
        Err(_) => return failure("文件不是 UTF-8 文本或无法读取。"),
    };
    let _ = metadata;
    ToolExecution {
        activity: format!("读取文件：{}", path.display()),
        result: json!({"ok":true,"path":path,"content":content}).to_string(),
    }
}

fn write_text_file(arguments: &serde_json::Map<String, Value>) -> ToolExecution {
    let path = match safe_file_path(arguments) {
        Ok(path) => path,
        Err(error) => return failure(&error),
    };
    let content = match arguments.get("content").and_then(Value::as_str) {
        Some(content) if content.len() <= MAX_TEXT_FILE_BYTES as usize => content,
        Some(_) => return failure("写入内容超过 512 KiB。"),
        None => return failure("缺少文本内容。"),
    };
    let overwrite = arguments
        .get("overwrite")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if path.exists() && !overwrite {
        return failure("目标文件已存在，未覆盖。");
    }
    match fs::write(&path, content) {
        Ok(()) => ToolExecution {
            activity: format!("写入文件：{}", path.display()),
            result: json!({"ok":true,"path":path,"bytes":content.len()}).to_string(),
        },
        Err(error) => failure(&format!("写入文件失败：{error}")),
    }
}

fn run_terminal(
    arguments: &serde_json::Map<String, Value>,
    default_action_directory: Option<&str>,
) -> ToolExecution {
    let command = match terminal_command(arguments) {
        Ok(command) => command,
        Err(error) => return failure(&error),
    };
    let cwd = match terminal_cwd(arguments, default_action_directory) {
        Ok(cwd) => cwd,
        Err(error) => return failure(&error),
    };
    let timeout_seconds = arguments
        .get("timeout_seconds")
        .and_then(Value::as_u64)
        .unwrap_or(30)
        .clamp(1, MAX_TERMINAL_TIMEOUT_SECONDS);
    match run_powershell(&command, &cwd, Duration::from_secs(timeout_seconds)) {
        Ok((success, output, truncated, exit_code)) => ToolExecution {
            activity: format!("运行命令：{command}"),
            result: json!({
                "ok": success,
                "command": command,
                "cwd": cwd,
                "exit_code": exit_code,
                "output": output,
                "truncated": truncated,
            })
            .to_string(),
        },
        Err(error) => failure(&error),
    }
}

fn terminal_command(arguments: &serde_json::Map<String, Value>) -> Result<String, String> {
    let command = arguments
        .get("command")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "缺少要执行的命令。".to_string())?;
    if command.chars().count() > MAX_TERMINAL_COMMAND_CHARS {
        return Err("命令不能超过 8000 个字符。".to_string());
    }
    Ok(command.to_string())
}

fn terminal_cwd(
    arguments: &serde_json::Map<String, Value>,
    default_action_directory: Option<&str>,
) -> Result<PathBuf, String> {
    let cwd = match arguments.get("cwd").and_then(Value::as_str) {
        Some(value) if !value.trim().is_empty() => PathBuf::from(value.trim()),
        _ => match default_action_directory {
            Some(directory) if !directory.trim().is_empty() => PathBuf::from(directory),
            _ => std::env::current_dir().map_err(|error| format!("无法获取默认目录：{error}"))?,
        },
    };
    if !cwd.is_absolute() || !cwd.is_dir() {
        return Err("工作目录必须是存在的 Windows 绝对目录。".to_string());
    }
    let text = cwd.to_string_lossy().to_ascii_lowercase();
    if [
        "\\windows",
        "\\program files",
        "\\programdata",
        "\\appdata",
        "\\.ssh",
    ]
    .iter()
    .any(|part| text.contains(part))
    {
        return Err("不能在受保护目录中运行命令。".to_string());
    }
    Ok(cwd)
}

fn run_powershell(
    command: &str,
    cwd: &Path,
    timeout: Duration,
) -> Result<(bool, String, bool, Option<i32>), String> {
    let mut child = Command::new("powershell.exe")
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            command,
        ])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("无法启动 PowerShell：{error}"))?;
    let _job = assign_kill_on_close_job(&child)?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取命令输出。".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "无法读取命令错误输出。".to_string())?;
    let read_stdout = std::thread::spawn(move || read_limited(stdout, MAX_TERMINAL_OUTPUT_BYTES));
    let read_stderr = std::thread::spawn(move || read_limited(stderr, MAX_TERMINAL_OUTPUT_BYTES));
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child
            .try_wait()
            .map_err(|error| format!("无法等待命令：{error}"))?
        {
            break status;
        }
        if started.elapsed() >= timeout {
            let _ = child.kill();
            let _ = child.wait();
            let _ = read_stdout.join();
            let _ = read_stderr.join();
            return Err("命令超时，已终止进程树。".to_string());
        }
        std::thread::sleep(Duration::from_millis(25));
    };
    let (stdout, stdout_truncated) = read_stdout
        .join()
        .map_err(|_| "命令输出线程异常。".to_string())?;
    let (stderr, stderr_truncated) = read_stderr
        .join()
        .map_err(|_| "命令错误输出线程异常。".to_string())?;
    let mut output = String::from_utf8_lossy(&stdout).to_string();
    if !stderr.is_empty() {
        if !output.is_empty() {
            output.push('\n');
        }
        output.push_str(&String::from_utf8_lossy(&stderr));
    }
    Ok((
        status.success(),
        output,
        stdout_truncated || stderr_truncated,
        status.code(),
    ))
}

fn read_limited(mut reader: impl Read, limit: usize) -> (Vec<u8>, bool) {
    let mut output = Vec::new();
    let mut buffer = [0_u8; 4096];
    let mut truncated = false;
    loop {
        let count = match reader.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(count) => count,
        };
        let remaining = limit.saturating_sub(output.len());
        if remaining == 0 {
            truncated = true;
            continue;
        }
        let copied = remaining.min(count);
        output.extend_from_slice(&buffer[..copied]);
        truncated |= copied < count;
    }
    (output, truncated)
}

#[cfg(windows)]
struct KillOnCloseJob(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for KillOnCloseJob {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(windows)]
fn assign_kill_on_close_job(child: &std::process::Child) -> Result<KillOnCloseJob, String> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::{
        Foundation::HANDLE,
        System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
            SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
        },
    };

    let job = unsafe { CreateJobObjectW(None, windows::core::w!("YouAiAssistantTerminal")) }
        .map_err(|error| format!("无法创建命令 Job Object：{error}"))?;
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &limits as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    }
    .map_err(|error| format!("无法配置命令 Job Object：{error}"))?;
    let process = HANDLE(child.as_raw_handle() as *mut _);
    unsafe { AssignProcessToJobObject(job, process) }
        .map_err(|error| format!("无法将命令放入 Job Object：{error}"))?;
    Ok(KillOnCloseJob(job))
}

#[cfg(not(windows))]
fn assign_kill_on_close_job(_child: &std::process::Child) -> Result<(), String> {
    Ok(())
}

fn safe_file_path(arguments: &serde_json::Map<String, Value>) -> Result<&Path, String> {
    let value = arguments
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "缺少文件路径。".to_string())?;
    let path = Path::new(value.trim());
    if !path.is_absolute() || path.file_name().is_none() {
        return Err("只接受具体的 Windows 绝对文件路径。".to_string());
    }
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err("路径不能包含 ..。".to_string());
    }
    let text = path.to_string_lossy().to_ascii_lowercase();
    if [
        "\\windows\\",
        "\\program files\\",
        "\\programdata\\",
        "\\appdata\\",
        "\\.ssh\\",
        ".env",
    ]
    .iter()
    .any(|part| text.contains(part))
    {
        return Err("该路径属于受保护区域，工具不会访问。".to_string());
    }
    Ok(path)
}

fn safe_directory_path(arguments: &serde_json::Map<String, Value>) -> Result<&Path, String> {
    let value = arguments
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| "缺少目录路径。".to_string())?;
    let path = Path::new(value.trim());
    if !path.is_absolute() || !path.is_dir() {
        return Err("只接受存在的 Windows 绝对目录路径。".to_string());
    }
    if path
        .components()
        .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err("路径不能包含 ..。".to_string());
    }
    let text = path.to_string_lossy().to_ascii_lowercase();
    if [
        "\\windows",
        "\\program files",
        "\\programdata",
        "\\appdata",
        "\\.ssh",
    ]
    .iter()
    .any(|part| text.contains(part))
    {
        return Err("该目录属于受保护区域，工具不会访问。".to_string());
    }
    Ok(path)
}

fn failure(message: &str) -> ToolExecution {
    ToolExecution {
        activity: format!("工具未执行：{message}"),
        result: json!({"ok":false,"error":message}).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_reply_keeps_only_user_visible_content() {
        let action = parse_fallback(r#"{"action":"reply","content":"完成了"}"#)
            .expect("parse fallback reply");
        assert!(matches!(action, FallbackAction::Reply(content) if content == "完成了"));
    }

    #[test]
    fn terminal_request_is_marked_as_a_command() {
        let request =
            request("run_terminal", r#"{"command":"Get-Date"}"#).expect("terminal request");
        assert_eq!(request.operation, AgentOperation::RunCommand);
        assert_eq!(request.detail, "Get-Date");
    }

    #[test]
    fn web_search_is_read_only_network_operation() {
        let request = request("web_search", r#"{"query":"北京天气"}"#).expect("search request");
        assert_eq!(request.operation, AgentOperation::NetworkRequest);
        assert_eq!(request.detail, "北京天气");
    }
}
