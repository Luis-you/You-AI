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
  return dashboardRequest(`/api/cron/jobs/${encodeURIComponent(id)}?profile=default`, { method: "DELETE" });
}
