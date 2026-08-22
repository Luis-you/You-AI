import { invoke } from "@tauri-apps/api/core";

// MCP 服务器客户端。

export type McpServerConfig = {
  name: string;
  transportKind: "stdio" | "http";
  command: string | null;
  args: string[];
  url: string | null;
  enabled: boolean;
};

export async function listMcpServers(): Promise<McpServerConfig[]> {
  return invoke<McpServerConfig[]>("mcp_list");
}

export async function addMcpServer(input: McpServerConfig): Promise<McpServerConfig[]> {
  return invoke<McpServerConfig[]>("mcp_add", { input });
}

export async function setMcpEnabled(name: string, enabled: boolean): Promise<McpServerConfig[]> {
  return invoke<McpServerConfig[]>("mcp_set_enabled", { name, enabled });
}

export async function deleteMcpServer(name: string): Promise<McpServerConfig[]> {
  return invoke<McpServerConfig[]>("mcp_delete", { name });
}
