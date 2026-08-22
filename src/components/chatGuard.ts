// 会话并发守卫单一来源（防按钮禁用/逻辑守卫两处判断遗漏）：
// - 任务进行中可新建/切换会话（按会话并发）；
// - 同一会话流式中禁止发送/删除；其它会话可并行提交。

/** 任务进行中可新建会话（并发语义）。 */
export function canCreateSession(_streaming: boolean): boolean {
  return true;
}

/** 任务进行中可切换历史会话（并发语义）。 */
export function canSwitchSession(_streaming: boolean): boolean {
  return true;
}

/** 任务进行中禁止删除会话（防删任务会话）。 */
export function canDeleteSession(streaming: boolean): boolean {
  return !streaming;
}

/**
 * 发送守卫：本窗口流式中禁发；当前显示会话在流式中（另一窗口/后台在跑）禁发；
 * 其它会话可并行提交。
 */
export function canSubmit(
  streaming: boolean,
  sessionStreaming: boolean,
): boolean {
  return !streaming && !sessionStreaming;
}
