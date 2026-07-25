import { invoke, isTauri } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import "./App.css";

type CoreState = "ready" | "preview" | "error";

type CoreStatus = {
  appName: string;
  version: string;
  state: CoreState;
};

const browserPreviewStatus: CoreStatus = {
  appName: "You AI",
  version: "0.1.0",
  state: "preview",
};

const statusLabels: Record<CoreState | "loading", string> = {
  ready: "核心就绪",
  preview: "浏览器预览",
  error: "核心不可用",
  loading: "正在连接",
};

function App() {
  const [coreStatus, setCoreStatus] = useState<CoreStatus | null>(null);

  useEffect(() => {
    if (!isTauri()) {
      setCoreStatus(browserPreviewStatus);
      return;
    }

    invoke<CoreStatus>("get_core_status")
      .then(setCoreStatus)
      .catch(() =>
        setCoreStatus({ ...browserPreviewStatus, state: "error" }),
      );
  }, []);

  const currentState = coreStatus?.state ?? "loading";

  return (
    <div className="app-shell">
      <header className="topbar">
        <div className="identity">
          <span className="monogram" aria-hidden="true">
            Y
          </span>
          <div>
            <strong>You AI</strong>
            <span>辉夜</span>
          </div>
        </div>

        <div className="runtime-state" aria-live="polite">
          <span
            className={`status-dot status-dot--${currentState}`}
            aria-hidden="true"
          />
          {statusLabels[currentState]}
        </div>
      </header>

      <main className="workspace">
        <section className="avatar-stage" aria-label="Live2D 舞台">
          <div className="stage-label">LIVE2D</div>
          <div className="avatar-placeholder" aria-hidden="true">
            <span>辉夜</span>
          </div>
          <div className="stage-status">
            <span>模型待加载</span>
            <span>阶段 0</span>
          </div>
        </section>

        <section className="conversation" aria-label="对话区域">
          <header className="conversation-header">
            <div>
              <span className="eyebrow">CONVERSATION</span>
              <h1>对话</h1>
            </div>
            <span className="mode-label">本地优先</span>
          </header>

          <div className="timeline">
            <article className="message">
              <span className="speaker">辉夜</span>
              <p>我在。</p>
            </article>
          </div>

          <div className="composer" aria-disabled="true">
            <span>对话服务尚未连接</span>
            <span className="composer-state">P0-001</span>
          </div>
        </section>
      </main>

      <footer className="statusbar">
        <span>{coreStatus?.appName ?? "You AI"}</span>
        <span>v{coreStatus?.version ?? "0.1.0"}</span>
      </footer>
    </div>
  );
}

export default App;
