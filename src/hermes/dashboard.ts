import { invoke } from "@tauri-apps/api/core";

export type HermesSkill = {
  name: string;
  description?: string;
  category?: string;
  enabled: boolean;
  provenance?: string;
  usage?: number;
};

export type HermesMcpServer = {
  name: string;
  transport: "stdio" | "http" | "unknown";
  command?: string | null;
  url?: string | null;
  args?: string[];
  enabled: boolean;
};

export type HermesCronJob = {
  id: string;
  name?: string;
  prompt?: string;
  schedule?: string | { expr?: string; run_at?: string; display?: string };
  schedule_display?: string;
  state?: "enabled" | "scheduled" | "paused" | "error" | "completed" | string;
  enabled?: boolean;
  next_run_at?: string;
  next_run?: string;
  last_run_at?: string;
  last_run?: string;
  last_status?: string;
  last_error?: string;
};

export type HermesSessionRow = {
  id: string;
  title?: string;
  preview?: string;
  is_active?: boolean;
  active?: boolean;
  started_at?: number;
  last_active?: number;
  message_count?: number;
  source?: string;
};

export type HermesCronRun = {
  id: string;
  started_at?: number;
  last_active?: number;
  ended_at?: number;
  is_active?: boolean;
};

export type HermesHubSkill = {
  name: string;
  description?: string;
  source?: string;
  identifier: string;
  trust_level?: string;
  repo?: string;
  tags?: string[];
  installed?: boolean;
};

export type HermesHubScanResult = {
  name?: string;
  source?: string;
  trust_level?: string;
  verdict?: string;
  summary?: string;
  policy?: string;
  policy_reason?: string;
  findings?: Array<{ severity?: string; category?: string; file?: string; line?: number; description?: string }>;
  severity_counts?: Record<string, number>;
};

type DashboardRequestOptions = {
  method?: "GET" | "POST" | "PUT" | "DELETE";
  body?: unknown;
};

export async function dashboardRequest<T>(path: string, options: DashboardRequestOptions = {}): Promise<T> {
  return invoke<T>("hermes_dashboard_request", {
    input: { path, method: options.method ?? "GET", body: options.body },
  });
}

export async function listHermesSkills() {
  return dashboardRequest<HermesSkill[]>("/api/skills");
}

export async function toggleHermesSkill(name: string, enabled: boolean) {
  return dashboardRequest("/api/skills/toggle", {
    method: "PUT",
    body: { name, enabled },
  });
}

export async function listHermesMcpServers() {
  const result = await dashboardRequest<{ servers?: HermesMcpServer[] }>("/api/mcp/servers");
  return Array.isArray(result.servers) ? result.servers : [];
}

export async function addHermesMcpServer(input: {
  name: string;
  command?: string;
  args?: string[];
  url?: string;
}) {
  return dashboardRequest<HermesMcpServer>("/api/mcp/servers", {
    method: "POST",
    body: input,
  });
}

export async function setHermesMcpEnabled(name: string, enabled: boolean) {
  return dashboardRequest(`/api/mcp/servers/${encodeURIComponent(name)}/enabled`, {
    method: "PUT",
    body: { enabled },
  });
}

export async function removeHermesMcpServer(name: string) {
  return dashboardRequest(`/api/mcp/servers/${encodeURIComponent(name)}`, { method: "DELETE" });
}

export async function listHermesCronJobs() {
  return dashboardRequest<HermesCronJob[]>("/api/cron/jobs?profile=default");
}

export async function createHermesCronJob(input: { name?: string; prompt: string; schedule: string }) {
  return dashboardRequest<HermesCronJob>("/api/cron/jobs?profile=default", {
    method: "POST",
    body: { ...input, deliver: "local" },
  });
}

export async function setHermesCronJobPaused(id: string, paused: boolean) {
  return dashboardRequest(`/api/cron/jobs/${encodeURIComponent(id)}/${paused ? "pause" : "resume"}?profile=default`, {
    method: "POST",
  });
}

export async function triggerHermesCronJob(id: string) {
  return dashboardRequest(`/api/cron/jobs/${encodeURIComponent(id)}/trigger?profile=default`, {
    method: "POST",
  });
}

export async function removeHermesCronJob(id: string) {
  const result = await dashboardRequest(
    `/api/cron/jobs/${encodeURIComponent(id)}?profile=default`,
    { method: "DELETE" },
  );
  // 同步丢弃桌面端投递缓存，避免「删了还提醒」。
  await invoke("forget_cron_delivery", { jobId: id }).catch(() => undefined);
  return result;
}

export async function listHermesCronJobRuns(id: string, limit = 10) {
  const result = await dashboardRequest<{ runs?: HermesCronRun[] }>(
    `/api/cron/jobs/${encodeURIComponent(id)}/runs?profile=default&limit=${limit}`,
  );
  return Array.isArray(result.runs) ? result.runs : [];
}

export async function listHermesSessionRows(limit = 50) {
  const result = await dashboardRequest<HermesSessionRow[] | { sessions?: HermesSessionRow[] }>(
    // 运行时 0.19.0 的 /api/sessions 只接受列名作 order（desc/asc 会 400），
    // 用 created 保证 TaskStatusPanel「进行中」分组与 isStreaming 恢复探测可用。
    `/api/sessions?limit=${limit}&offset=0&order=created`,
  );
  if (Array.isArray(result)) return result;
  return Array.isArray(result.sessions) ? result.sessions : [];
}

export async function listHermesHubFeatured() {
  const result = await dashboardRequest<{ featured?: HermesHubSkill[] }>("/api/skills/hub/sources");
  return Array.isArray(result.featured) ? result.featured : [];
}

export async function searchHermesSkillHub(query: string, limit = 20) {
  const result = await dashboardRequest<{ results?: HermesHubSkill[] }>(
    `/api/skills/hub/search?q=${encodeURIComponent(query)}&source=all&limit=${limit}`,
  );
  return Array.isArray(result.results) ? result.results : [];
}

export async function previewHermesHubSkill(identifier: string) {
  return dashboardRequest<{ name?: string; description?: string; skill_md?: string; source?: string }>(
    `/api/skills/hub/preview?identifier=${encodeURIComponent(identifier)}`,
  );
}

export async function scanHermesHubSkill(identifier: string) {
  return dashboardRequest<HermesHubScanResult>(
    `/api/skills/hub/scan?identifier=${encodeURIComponent(identifier)}`,
  );
}

export async function installHermesHubSkill(identifier: string) {
  return dashboardRequest<{ ok?: boolean; pid?: number; name?: string }>("/api/skills/hub/install", {
    method: "POST",
    body: { identifier },
  });
}

export async function uninstallHermesHubSkill(name: string) {
  return dashboardRequest<{ ok?: boolean; pid?: number; name?: string }>("/api/skills/hub/uninstall", {
    method: "POST",
    body: { name },
  });
}

export async function getHermesActionStatus(name: string) {
  return dashboardRequest<{ status?: string; state?: string; running?: boolean; exit_code?: number | null }>(
    `/api/actions/${encodeURIComponent(name)}/status`,
  );
}
