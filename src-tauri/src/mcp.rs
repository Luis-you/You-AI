//! MCP 服务器接入：通过 rig 的 `McpClientHandler` 连接 MCP 服务器，工具经
//! `AgentBuilder::rmcp_tools` 静态注册进 Agent（与内置工具共存）。连接按服务器名
//! 缓存复用（`ServerSink` 保持连接存活），连接失败的服务器跳过并回报错误。

use crate::settings::McpServerConfig;
use rig::tool::rmcp::McpClientHandler;
use rmcp::{
    model::{ClientCapabilities, ClientInfo, Implementation, Tool},
    service::ServerSink,
    transport::{
        child_process::TokioChildProcess,
        streamable_http_client::StreamableHttpClientTransport,
    },
};
use std::collections::HashMap;
use std::sync::Mutex;

pub(crate) struct McpRuntime {
    inner: Mutex<HashMap<String, McpConnection>>,
    /// 失败退避：服务器名 -> (最后失败时间, 错误信息)。60 秒内不重试。
    failed: Mutex<HashMap<String, (std::time::Instant, String)>>,
    /// 首次连接竞态守卫：两个并发 ensure_connected 同时未命中缓存时会各自
    /// spawn 子进程双连；用异步互斥串行化「未命中 → 连接 → 写入缓存」区段。
    connect_lock: tokio::sync::Mutex<()>,
}

const FAILURE_BACKOFF: std::time::Duration = std::time::Duration::from_secs(60);

struct McpConnection {
    /// 保持连接存活并转发工具调用。
    _service: rmcp::service::RunningService<rmcp::service::RoleClient, McpClientHandler>,
    sink: ServerSink,
    tools: Vec<Tool>,
}

/// 已连接服务器暴露给 Agent 的工具与调用通道。
pub(crate) struct McpTools {
    pub(crate) sink: ServerSink,
    pub(crate) tools: Vec<Tool>,
}

impl McpRuntime {
    pub(crate) fn new() -> Self {
        Self {
            inner: Mutex::new(HashMap::new()),
            failed: Mutex::new(HashMap::new()),
            connect_lock: tokio::sync::Mutex::new(()),
        }
    }

    /// 确保指定服务器已连接，返回其工具列表（供 rmcp_tools 注册）。
    pub(crate) async fn ensure_connected(&self, config: &McpServerConfig) -> Result<McpTools, String> {
        {
            let inner = self.inner.lock().expect("mcp inner lock");
            if let Some(connection) = inner.get(&config.name) {
                return Ok(McpTools {
                    sink: connection.sink.clone(),
                    tools: connection.tools.clone(),
                });
            }
        }
        // 串行化连接过程，并在拿到锁后复查缓存（可能已被并发调用连上）。
        let _connect_guard = self.connect_lock.lock().await;
        {
            let inner = self.inner.lock().expect("mcp inner lock");
            if let Some(connection) = inner.get(&config.name) {
                return Ok(McpTools {
                    sink: connection.sink.clone(),
                    tools: connection.tools.clone(),
                });
            }
        }
        {
            let failed = self.failed.lock().expect("mcp failed lock");
            if let Some((last_failure, message)) = failed.get(&config.name) {
                if last_failure.elapsed() < FAILURE_BACKOFF {
                    return Err(format!("MCP「{}」最近连接失败，{} 秒内不重试：{message}", config.name, FAILURE_BACKOFF.as_secs()));
                }
            }
        }
        let client_info = ClientInfo::new(
            ClientCapabilities::default(),
            Implementation::new("you-ai", env!("CARGO_PKG_VERSION")),
        );
        // rig 的 McpClientHandler 要求 ToolServer 句柄；工具经 rmcp_tools 静态注册进
        // AgentBuilder（不使用 ToolServer 动态路径），这里传一次性句柄满足构造要求。
        let tool_server = rig::tool::server::ToolServer::new().run();
        let handler = McpClientHandler::new(client_info, tool_server);

        let service = if config.transport_kind == "stdio" {
            let command = config
                .command
                .as_deref()
                .ok_or_else(|| format!("MCP「{}」缺少启动命令。", config.name))?;
            // Windows 上 npx/uvx 等实际是 .cmd 批处理，CreateProcess 不会按后缀解析，
            // 依次尝试原名与常见可执行后缀，第一个能 spawn 的生效。
            let mut last_error: Option<String> = None;
            let mut spawned = None;
            for candidate in stdio_command_candidates(command) {
                let mut cmd = tokio::process::Command::new(&candidate);
                cmd.args(&config.args);
                match TokioChildProcess::builder(cmd).spawn() {
                    Ok(pair) => {
                        spawned = Some(pair);
                        break;
                    }
                    Err(error) => last_error = Some(format!("{candidate}: {error}")),
                }
            }
            let (transport, stderr) = spawned.ok_or_else(|| {
                format!(
                    "无法启动 MCP「{}」：{}",
                    config.name,
                    last_error.unwrap_or_else(|| "未知错误".to_string())
                )
            })?;
            // 子进程 stderr 必须持续消费：npm/node 的日志写满 OS 管道（Windows 64KB）
            // 后子进程阻塞写，stdio 协议随之死锁。后台读掉并限流记诊断。
            if let Some(mut stderr) = stderr {
                let server_name = config.name.clone();
                tauri::async_runtime::spawn(async move {
                    use tokio::io::{AsyncBufReadExt, BufReader};
                    let mut lines = BufReader::new(&mut stderr).lines();
                    let mut logged = 0usize;
                    while let Ok(Some(line)) = lines.next_line().await {
                        if logged < 20 {
                            logged += 1;
                            crate::memory_bridge::diag_log(&format!("[mcp] \"{server_name}\" stderr: {}", line.chars().take(160).collect::<String>()));
                        }
                    }
                });
            }
            handler
                .connect(transport)
                .await
                .map_err(|error| format!("连接 MCP「{}」失败：{error}", config.name))?
        } else if config.transport_kind == "http" {
            let url = config
                .url
                .as_deref()
                .ok_or_else(|| format!("MCP「{}」缺少服务地址。", config.name))?;
            let transport = StreamableHttpClientTransport::from_uri(url.to_string());
            handler
                .connect(transport)
                .await
                .map_err(|error| format!("连接 MCP「{}」失败：{error}", config.name))?
        } else {
            return Err(format!("MCP「{}」传输类型不支持：{}", config.name, config.transport_kind));
        };

        let tools = service
            .peer()
            .list_all_tools()
            .await
            .map_err(|error| format!("读取 MCP「{}」工具列表失败：{error}", config.name))?;
        let sink = service.peer().clone();
        let result = McpTools {
            sink: sink.clone(),
            tools: tools.clone(),
        };
        self.inner.lock().expect("mcp inner lock").insert(
            config.name.clone(),
            McpConnection {
                _service: service,
                sink,
                tools,
            },
        );
        // 成功后清除失败标记。
        self.failed.lock().expect("mcp failed lock").remove(&config.name);
        crate::memory_bridge::diag_log(&format!(
            "[mcp] connected \"{}\" transport={} tools={}",
            config.name,
            config.transport_kind,
            result.tools.len()
        ));
        Ok(result)
    }

    /// 连接失败记录（带退避）。
    pub(crate) fn record_failure(&self, name: &str, message: String) {
        crate::memory_bridge::diag_log(&format!("[mcp] connect failed \"{name}\": {message}"));
        let mut failed = self.failed.lock().expect("mcp lock");
        failed.insert(name.to_string(), (std::time::Instant::now(), message));
    }

    /// 服务器停用/删除时断开缓存（连接被 drop，下次连接会重建），并清除失败标记。
    pub(crate) fn disconnect(&self, name: &str) {
        let removed = {
            let mut inner = self.inner.lock().expect("mcp lock");
            inner.remove(name)
        };
        {
            let mut failed = self.failed.lock().expect("mcp lock");
            failed.remove(name);
        }
        // service/transport 持有 tokio 子进程管道与异步资源：在 runtime 外的线程
        // （tauri sync command 线程池）直接 drop 会因缺少 reactor 上下文卡死/panic。
        // 移到 tokio runtime 线程完成 drop 与子进程回收。
        if let Some(connection) = removed {
            tauri::async_runtime::spawn(async move {
                drop(connection);
            });
        }
    }
}

/// stdio 启动命令候选：Windows 上 npx/uvx 等是 .cmd 批处理，CreateProcess 不做
/// PATHEXT 解析，依次尝试原名与常见可执行后缀。
fn stdio_command_candidates(command: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let lower = command.to_lowercase();
        if lower.ends_with(".exe") || lower.ends_with(".cmd") || lower.ends_with(".bat") {
            vec![command.to_string()]
        } else {
            vec![
                command.to_string(),
                format!("{command}.cmd"),
                format!("{command}.exe"),
                format!("{command}.bat"),
            ]
        }
    }
    #[cfg(not(windows))]
    {
        vec![command.to_string()]
    }
}
