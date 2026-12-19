use std::{
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Mutex,
    time::Duration,
};

use crate::settings::DEFAULT_LOCAL_TTS_URL;

pub(crate) struct LocalTtsRuntime(Mutex<Option<Child>>);

impl Default for LocalTtsRuntime {
    fn default() -> Self {
        Self(Mutex::new(None))
    }
}

impl LocalTtsRuntime {
    pub(crate) fn ensure_started(&self, url: &str) -> Result<bool, String> {
        if url != DEFAULT_LOCAL_TTS_URL {
            return Ok(false);
        }

        let mut child = self.0.lock().expect("local tts runtime lock");
        if child
            .as_mut()
            .is_some_and(|running| running.try_wait().ok().flatten().is_none())
        {
            return Ok(false);
        }

        if default_port_is_in_use() {
            return Ok(false);
        }

        let root = service_root()?;
        let python = root.join(".venv").join("Scripts").join("python.exe");
        let script = root.join("serve.py");
        if !python.is_file() || !script.is_file() {
            // 不写死机器路径（D-013）：报告实际探测到的目录，便于任意安装位置排障。
            return Err(format!(
                "本地 CosyVoice 尚未安装：{} 下缺少 .venv\\Scripts\\python.exe 或 serve.py，请在该目录运行 install.ps1。",
                root.display()
            ));
        }

        let mut command = Command::new(python);
        command
            .arg(script)
            .current_dir(root)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        *child = Some(
            command
                .spawn()
                .map_err(|error| format!("无法启动本地 CosyVoice：{error}"))?,
        );
        Ok(true)
    }
}

fn default_port_is_in_use() -> bool {
    let address: SocketAddr = "127.0.0.1:17860"
        .parse()
        .expect("fixed local TTS socket address");
    TcpStream::connect_timeout(&address, Duration::from_millis(250)).is_ok()
}

fn service_root() -> Result<PathBuf, String> {
    let current = std::env::current_dir().map_err(|error| format!("无法读取当前目录：{error}"))?;
    let from_current = current.join("voice");
    if from_current.is_dir() {
        return Ok(from_current);
    }

    let from_source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .map(|root| root.join("voice"))
        .ok_or_else(|| "无法定位本地 CosyVoice 目录。".to_string())?;
    from_source
        .is_dir()
        .then_some(from_source)
        .ok_or_else(|| "无法定位本地 CosyVoice 目录。".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_address_is_not_managed_by_the_application() {
        assert!(!LocalTtsRuntime::default()
            .ensure_started("http://127.0.0.1:19000")
            .expect("custom endpoint is accepted"));
    }
}
