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
