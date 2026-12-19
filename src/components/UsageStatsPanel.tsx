import { invoke, isTauri } from "@tauri-apps/api/core";
import { BarChart3, RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

type UsageBreakdownRow = {
  name: string;
  calls: number;
  failedCalls: number;
  promptTokens: number;
  completionTokens: number;
  avgLatencyMs: number | null;
};

type UsageDayRow = {
  day: string;
  calls: number;
  failedCalls: number;
  promptTokens: number;
  completionTokens: number;
};

type UsageFailureRow = { category: string; calls: number };

type UsageStats = {
  totalCalls: number;
  completedCalls: number;
  failedCalls: number;
  cancelledCalls: number;
  promptTokens: number;
  completionTokens: number;
  avgLatencyMs: number | null;
  byCapability: UsageBreakdownRow[];
  byModel: UsageBreakdownRow[];
  byDay: UsageDayRow[];
  failureCategories: UsageFailureRow[];
};

const capabilityLabels: Record<string, string> = {
  "proactive.observation_insight": "主动观察判断",
  "vision.single_frame": "视觉理解",
  "tts.synthesize": "语音合成",
  "memory.extraction": "记忆提炼",
  "speech.condense": "播报精炼",
  "agent.chat": "对话",
  "agent.session_title": "会话命名",
  "codex.review": "Codex 复核",
};

const failureLabels: Record<string, string> = {
  authentication: "鉴权失败",
  invalid_request: "无效请求",
  rate_limited: "限流",
  server: "服务端错误",
  provider: "Provider 错误",
  network: "网络错误",
  timeout: "超时",
  protocol: "协议错误",
  no_content: "无内容返回",
  consumer: "消费失败",
  storage: "存储失败",
  unknown: "未知",
};

function errorMessage(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

function formatCount(value: number) {
  return value.toLocaleString("zh-CN");
}

function formatLatency(value: number | null) {
  if (value === null) return "—";
  if (value < 1000) return `${Math.round(value)} ms`;
  return `${(value / 1000).toFixed(1)} s`;
}

function capabilityName(name: string) {
  return capabilityLabels[name] ?? name;
}

function failureName(category: string) {
  return failureLabels[category] ?? category;
}

function dayLabel(day: string) {
  return day.length >= 10 ? day.slice(5) : day;
}

export function UsageStatsPanel() {
  const nativeRuntime = isTauri();
  const [stats, setStats] = useState<UsageStats | null>(null);
  const [message, setMessage] = useState("正在读取用量统计…");
  const [isLoading, setIsLoading] = useState(false);

  const loadStats = useCallback(async () => {
    if (!nativeRuntime) {
      setMessage("浏览器预览无法读取本机用量。");
      return;
    }

    setIsLoading(true);
    try {
      const loaded = await invoke<UsageStats>("get_usage_stats");
      setStats(loaded);
      setMessage(
        loaded.totalCalls > 0
          ? `共记录 ${formatCount(loaded.totalCalls)} 次已结束的模型调用。`
          : "还没有模型调用记录。开始聊天或任务后，这里会显示各能力的用量。",
      );
    } catch (error) {
      setMessage(errorMessage(error));
    } finally {
      setIsLoading(false);
    }
  }, [nativeRuntime]);

  useEffect(() => {
    void loadStats();
  }, [loadStats]);

  const maxDayCalls = stats ? Math.max(1, ...stats.byDay.map((row) => row.calls)) : 1;
  const totalTokens = stats ? stats.promptTokens + stats.completionTokens : 0;
  const failureCount = stats ? stats.failedCalls : 0;
  const breakdownRows = (rows: UsageBreakdownRow[]) =>
    rows.length > 0 ? (
      <table className="usage-table">
        <thead>
          <tr>
            <th>名称</th>
            <th>调用</th>
            <th>失败</th>
            <th>输入 token</th>
            <th>输出 token</th>
            <th>平均延迟</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.name}>
              <td>{capabilityName(row.name)}</td>
              <td>{formatCount(row.calls)}</td>
              <td>{row.failedCalls > 0 ? formatCount(row.failedCalls) : "—"}</td>
              <td>{formatCount(row.promptTokens)}</td>
              <td>{formatCount(row.completionTokens)}</td>
              <td>{formatLatency(row.avgLatencyMs)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    ) : (
      <p className="usage-empty-note">暂无记录。</p>
    );

  return (
    <>
      <header className="room-heading room-heading--compact">
        <span className="room-heading__eyebrow">用量统计</span>
        <h1>模型调用都花在了哪里。</h1>
        <p>只记录模型、能力、耗时、token 与失败类别等元数据，不保存任何对话正文。</p>
      </header>

      <div className="usage-toolbar">
        <button
          className="room-secondary-button"
          type="button"
          disabled={isLoading}
          onClick={() => void loadStats()}
        >
          <RefreshCw className={isLoading ? "spin" : undefined} size={15} aria-hidden="true" />
          刷新统计
        </button>
        <p className="usage-status" aria-live="polite">
          {isLoading && <RefreshCw className="spin" size={14} aria-hidden="true" />}
          {message}
        </p>
      </div>

      {stats && (
        <>
          <section className="usage-summary" aria-label="用量汇总">
            <article className="usage-summary__card">
              <span>总调用</span>
              <strong>{formatCount(stats.totalCalls)}</strong>
              <em>成功 {formatCount(stats.completedCalls)} · 失败 {formatCount(stats.failedCalls)} · 取消 {formatCount(stats.cancelledCalls)}</em>
            </article>
            <article className="usage-summary__card">
              <span>Token 用量</span>
              <strong>{formatCount(totalTokens)}</strong>
              <em>输入 {formatCount(stats.promptTokens)} · 输出 {formatCount(stats.completionTokens)}</em>
            </article>
            <article className="usage-summary__card">
              <span>平均延迟</span>
              <strong>{formatLatency(stats.avgLatencyMs)}</strong>
              <em>仅统计成功完成的调用</em>
            </article>
            <article className="usage-summary__card">
              <span>失败率</span>
              <strong>
                {stats.totalCalls > 0
                  ? `${((failureCount / stats.totalCalls) * 100).toFixed(1)}%`
                  : "—"}
              </strong>
              <em>失败 {formatCount(failureCount)} 次，按类别见下方</em>
            </article>
          </section>

          {stats.byDay.length > 0 && (
            <section className="usage-card" aria-label="近 14 天调用趋势">
              <div className="usage-card__heading">
                <span><BarChart3 size={17} aria-hidden="true" /></span>
                <div>
                  <strong>近 14 天调用趋势</strong>
                  <p>按调用发生日期统计；柱高对应当天调用次数。</p>
                </div>
              </div>
              <div className="usage-bars" role="img" aria-label="每日调用次数柱状图">
                {stats.byDay.map((row) => (
                  <div className="usage-bar" key={row.day} title={`${row.day}：${formatCount(row.calls)} 次${row.failedCalls > 0 ? `，失败 ${row.failedCalls} 次` : ""}`}>
                    <div className="usage-bar__track">
                      <div
                        className={`usage-bar__fill${row.failedCalls > 0 ? " usage-bar__fill--failed" : ""}`}
                        style={{ height: `${Math.max(6, (row.calls / maxDayCalls) * 100)}%` }}
                      />
                    </div>
                    <span>{dayLabel(row.day)}</span>
                    <em>{formatCount(row.calls)}</em>
                  </div>
                ))}
              </div>
            </section>
          )}

          <section className="usage-card" aria-label="按能力统计">
            <div className="usage-card__heading">
              <span><BarChart3 size={17} aria-hidden="true" /></span>
              <div>
                <strong>按能力</strong>
                <p>每条模型路由的能力名进入调用记录，这里展示实际分布。</p>
              </div>
            </div>
            {breakdownRows(stats.byCapability)}
          </section>

          <section className="usage-card" aria-label="按模型统计">
            <div className="usage-card__heading">
              <span><BarChart3 size={17} aria-hidden="true" /></span>
              <div>
                <strong>按模型</strong>
                <p>实际使用的模型 ID 与各自用量。</p>
              </div>
            </div>
            {breakdownRows(stats.byModel)}
          </section>

          <section className="usage-card" aria-label="失败类别">
            <div className="usage-card__heading">
              <span><BarChart3 size={17} aria-hidden="true" /></span>
              <div>
                <strong>失败类别</strong>
                <p>失败调用的归一化原因分布；限流与超时通常可以稍后重试。</p>
              </div>
            </div>
            {stats.failureCategories.length > 0 ? (
              <ul className="usage-failures">
                {stats.failureCategories.map((row) => (
                  <li key={row.category}>
                    <span>{failureName(row.category)}</span>
                    <em>{formatCount(row.calls)}</em>
                  </li>
                ))}
              </ul>
            ) : (
              <p className="usage-empty-note">暂无失败记录。</p>
            )}
          </section>
        </>
      )}
    </>
  );
}
