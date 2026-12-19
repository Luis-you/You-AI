import { invoke } from "@tauri-apps/api/core";

// 本地定时任务客户端（自研内核 storage.cron_jobs 表）。

export type CronJob = {
  id: string;
  name: string | null;
  prompt: string;
  scheduleKind: "once" | "interval" | "daily";
  scheduleValue: string;
  enabled: boolean;
  task: boolean;
  nextRunAt: string | null;
  lastRunAt: string | null;
  lastStatus: string | null;
  createdAt: string;
};

export type CronSchedule = {
  kind: "once" | "interval" | "daily";
  value: string;
};

// 解析用户输入：支持 "30m"/"2h"/"1d"（间隔）、"每天 9:00"/"09:00"（每日）、
// "once at 2026-08-05 14:00"（一次性）、五字段 cron（映射为 daily 的 HH:MM）。
export function parseCronSchedule(input: string): CronSchedule | null {
  const text = input.trim().toLowerCase();
  const intervalMatch = text.match(/^(?:every\s+)?(\d+)\s*(m|min|minute|h|hour|d|day|s|sec|second)s?$/);
  if (intervalMatch) {
    const amount = Number(intervalMatch[1]);
    const unit = intervalMatch[2][0];
    const seconds = unit === "s" ? amount : unit === "m" ? amount * 60 : unit === "h" ? amount * 3600 : amount * 86400;
    if (seconds > 0) return { kind: "interval", value: String(seconds) };
    return null;
  }
  const dailyMatch = text.match(/(?:每天|每日)?\s*(\d{1,2}):(\d{2})/);
  if (dailyMatch) {
    const hour = Number(dailyMatch[1]);
    const minute = Number(dailyMatch[2]);
    if (hour <= 23 && minute <= 59) {
      return { kind: "daily", value: `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}` };
    }
  }
  const onceMatch = text.match(/once\s+at\s+(\d{4}-\d{2}-\d{2})\s+(\d{1,2}):(\d{2})/);
  if (onceMatch) {
    const hour = Number(onceMatch[2]);
    const minute = Number(onceMatch[3]);
    if (hour <= 23 && minute <= 59) {
      // 转 UTC ISO（Rust 侧按 UTC 解析调度时间）。
      const local = new Date(`${onceMatch[1]}T${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}:00`);
      if (!Number.isNaN(local.getTime())) {
        return { kind: "once", value: local.toISOString().replace(/\.\d{3}Z$/, "Z") };
      }
    }
  }
  const cronMatch = text.match(/^(\d{1,2})\s+(\d{1,2})\s+\*\s+\*\s+\*$/);
  if (cronMatch) {
    const hour = Number(cronMatch[1]);
    const minute = Number(cronMatch[2]);
    if (hour <= 23 && minute <= 59) {
      return { kind: "daily", value: `${String(hour).padStart(2, "0")}:${String(minute).padStart(2, "0")}` };
    }
  }
  return null;
}

export async function listCronJobs(): Promise<CronJob[]> {
  return invoke<CronJob[]>("cron_list_jobs");
}

export async function createCronJob(input: {
  name?: string;
  prompt: string;
  scheduleKind: string;
  scheduleValue: string;
  /** true = 到点由阿洛娜真正执行并汇报结果；false = 只提醒。 */
  task?: boolean;
}): Promise<string> {
  return invoke<string>("cron_create_job", { input: { task: false, ...input } });
}

export async function setCronEnabled(jobId: string, enabled: boolean): Promise<void> {
  await invoke("cron_set_enabled", { jobId, enabled });
}

export async function deleteCronJob(jobId: string): Promise<void> {
  await invoke("cron_delete_job", { jobId });
}
