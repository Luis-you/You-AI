import { invoke, isTauri } from "@tauri-apps/api/core";
import { FileSearch, FolderKey, GitBranch, Search, Square } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

type CodeAuditEntry = {
  atMs: number;
  tool: "list_files" | "read_file" | "search_text" | "apply_patch" | "restore_patch" | "git_status" | "git_diff" | "run_test";
  relativePath: string | null;
  outcome: "allowed" | "denied" | "failed" | "cancelled";
  detail: string;
};

type CodeTask = {
  id: string;
  goal: string;
  workspace: string;
  status: "active" | "cancelled";
  allowedTools: string[];
  audit: CodeAuditEntry[];
  pendingPatch: PatchProposal | null;
  latestBackup: { relativePath: string; backupPath: string } | null;
  pendingTest: TestProposal | null;
};

type PatchProposal = {
  approvalToken: string;
  relativePath: string;
  expectedContent: string;
  replacement: string;
};

type DeclaredTest = { id: string; label: string; kind: "cargo_test" | "pnpm_test" };
type TestProposal = { approvalToken: string; id: string; label: string; timeoutSeconds: number };
type TestResult = { id: string; label: string; success: boolean; output: string; truncated: boolean };

type WorkerResponse =
  | { kind: "files"; entries: Array<{ relativePath: string; isDirectory: boolean }>; truncated: boolean }
  | { kind: "file"; relativePath: string; content: string; truncated: boolean }
  | { kind: "matches"; matches: Array<{ relativePath: string; line: number; text: string }>; truncated: boolean }
  | { kind: "git_output"; output: string; truncated: boolean };

const toolLabels: Record<CodeAuditEntry["tool"], string> = {
  list_files: "文件列表",
  read_file: "读取文件",
  search_text: "文本搜索",
  apply_patch: "补丁",
  restore_patch: "恢复",
  git_status: "Git 状态",
  git_diff: "Git 概览",
  run_test: "运行测试",
};

export function CodeAgentPanel() {
  const nativeRuntime = isTauri();
  const [task, setTask] = useState<CodeTask | null>(null);
  const [goal, setGoal] = useState("");
  const [workspace, setWorkspace] = useState("");
  const [confirmed, setConfirmed] = useState(false);
  const [query, setQuery] = useState("");
  const [message, setMessage] = useState("代码代理默认没有工作区权限。");
  const [result, setResult] = useState<WorkerResponse | null>(null);
  const [patchDraft, setPatchDraft] = useState<{ relativePath: string; expectedContent: string; replacement: string } | null>(null);
  const [proposal, setProposal] = useState<PatchProposal | null>(null);
  const [modelInstruction, setModelInstruction] = useState("");
  const [allowCodeProvider, setAllowCodeProvider] = useState(false);
  const [tests, setTests] = useState<DeclaredTest[]>([]);
  const [testProposal, setTestProposal] = useState<TestProposal | null>(null);
  const [testResult, setTestResult] = useState<TestResult | null>(null);
  const [busy, setBusy] = useState(false);

  const refreshTask = useCallback(async () => {
    if (!nativeRuntime) return;
    try {
      setTask(await invoke<CodeTask | null>("get_code_task"));
    } catch {
      setMessage("无法读取代码任务状态。");
    }
  }, [nativeRuntime]);

  useEffect(() => { void refreshTask(); }, [refreshTask]);

  const startTask = async () => {
    if (!nativeRuntime || !confirmed) return;
    setBusy(true);
    try {
      const next = await invoke<CodeTask>("start_code_task", { input: { goal, workspace } });
      setTask(next);
      setResult(null);
      setPatchDraft(null);
      setProposal(null);
      setMessage("工作区已授权给当前任务。现在仅能列出、读取和搜索代码。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  const cancelTask = async () => {
    if (!task || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<CodeTask>("cancel_code_task", { taskId: task.id });
      setTask(next);
      setProposal(null);
      setMessage("此任务已取消，后续工具请求会被拒绝。");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  const runTool = async (command: "code_list_files" | "code_search_text", input: Record<string, unknown>) => {
    if (!task || task.status !== "active" || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<WorkerResponse>(command, { input: { taskId: task.id, ...input } });
      setResult(next);
      if (next.kind === "file") setPatchDraft({ relativePath: next.relativePath, expectedContent: next.content, replacement: next.content });
      await refreshTask();
      setMessage("只读请求已由隔离 Tool Worker 完成。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
      await refreshTask();
    } finally {
      setBusy(false);
    }
  };

  const preparePatch = async () => {
    if (!task || !patchDraft || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<PatchProposal>("prepare_code_patch", { input: { taskId: task.id, ...patchDraft } });
      setProposal(next);
      await refreshTask();
      setMessage("补丁已生成预览。确认后只会写入这一份、且内容完全匹配的文件。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
      await refreshTask();
    } finally {
      setBusy(false);
    }
  };

  const applyPatch = async () => {
    if (!task || !proposal || !nativeRuntime) return;
    setBusy(true);
    try {
      const backup = await invoke<{ relativePath: string; backupPath: string }>("apply_code_patch", { input: { taskId: task.id, approvalToken: proposal.approvalToken } });
      setProposal(null);
      setPatchDraft(null);
      setMessage(`补丁已写入 ${backup.relativePath}，并已保存当前任务的短期恢复副本。`);
      await refreshTask();
      await readFile(backup.relativePath);
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
      await refreshTask();
    } finally {
      setBusy(false);
    }
  };

  const prepareRestore = async () => {
    if (!task || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<PatchProposal>("prepare_code_patch_restore", { taskId: task.id });
      setProposal(next);
      setPatchDraft(null);
      await refreshTask();
      setMessage("已生成恢复预览。确认后才会把上一次修改前的内容写回。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
      await refreshTask();
    } finally {
      setBusy(false);
    }
  };

  const readGit = async (command: "code_git_status" | "code_git_diff") => {
    if (!task || task.status !== "active" || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<WorkerResponse>(command, { taskId: task.id });
      setResult(next);
      await refreshTask();
      setMessage("Git 信息仅供当前界面查看；不会自动发送给模型或触发 Git 写操作。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
      await refreshTask();
    } finally {
      setBusy(false);
    }
  };

  const requestModelPatch = async () => {
    if (!task || !patchDraft || !allowCodeProvider || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<PatchProposal>("propose_code_patch", { input: { taskId: task.id, relativePath: patchDraft.relativePath, instruction: modelInstruction } });
      setProposal(next);
      await refreshTask();
      setMessage("代码模型已返回一个受控补丁预览；它尚未写入文件。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
      await refreshTask();
    } finally {
      setBusy(false);
    }
  };

  const loadTests = async () => {
    if (!task || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<DeclaredTest[]>("list_code_tests", { taskId: task.id });
      setTests(next);
      setMessage(next.length ? "已读取仓库声明的可执行测试。" : "没有发现可执行的仓库声明测试。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  const prepareTest = async (testId: string) => {
    if (!task || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<TestProposal>("prepare_code_test", { input: { taskId: task.id, testId } });
      setTestProposal(next);
      await refreshTask();
      setMessage("测试命令已就绪。确认后将运行该仓库已声明的测试；超时会自动终止。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  };

  const runTest = async () => {
    if (!task || !testProposal || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<TestResult>("run_code_test", { input: { taskId: task.id, approvalToken: testProposal.approvalToken } });
      setTestResult(next);
      setTestProposal(null);
      await refreshTask();
      setMessage(next.success ? "测试已通过。" : "测试已完成，但未通过；请查看输出。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
      await refreshTask();
    } finally {
      setBusy(false);
    }
  };

  const readFile = async (relativePath: string) => {
    if (!task || task.status !== "active" || !nativeRuntime) return;
    setBusy(true);
    try {
      const next = await invoke<WorkerResponse>("code_read_file", { input: { taskId: task.id, relativePath } });
      setResult(next);
      if (next.kind === "file") setPatchDraft({ relativePath: next.relativePath, expectedContent: next.content, replacement: next.content });
      await refreshTask();
      setMessage("文件已在当前任务的只读边界内读取。\n");
    } catch (error) {
      setMessage(error instanceof Error ? error.message : String(error));
      await refreshTask();
    } finally {
      setBusy(false);
    }
  };

  if (!nativeRuntime) {
    return <p className="voice-settings-note">浏览器预览不提供本机工作区授权。</p>;
  }

  return (
    <section className="code-agent-panel" aria-label="代码代理">
      {!task || task.status === "cancelled" ? (
        <div className="code-agent-card">
          <div className="code-agent-card__heading"><span><FolderKey size={18} /></span><div><strong>创建受限代码任务</strong><p>权限只属于这一次任务和这一个工作区；不会读取聊天、记忆、屏幕或 Provider 密钥。</p></div></div>
          <label>任务目标<textarea value={goal} maxLength={500} placeholder="例如：检查这个项目的登录流程" onChange={(event) => setGoal(event.target.value)} /></label>
          <label>工作区绝对路径<input value={workspace} placeholder="例如：F:/project" onChange={(event) => setWorkspace(event.target.value.replace(/\\/g, "/"))} /></label>
          <label className="code-agent-confirm"><input type="checkbox" checked={confirmed} onChange={(event) => setConfirmed(event.target.checked)} />我确认授权此文件夹及其普通子文件给当前任务。</label>
          <div className="code-agent-card__actions"><button className="room-primary-button" type="button" disabled={busy || !confirmed || !goal.trim() || !workspace.trim()} onClick={() => void startTask()}><FolderKey size={15} />授权并开始</button></div>
        </div>
      ) : (
        <>
          <div className="code-agent-task"><div><span>当前受限任务</span><strong>{task.goal}</strong><p>{task.workspace.replace(/\\/g, "/")}</p></div><button className="room-danger-button" type="button" disabled={busy} onClick={() => void cancelTask()}><Square size={14} />取消任务</button></div>
          <div className="code-agent-tools">
            <button className="room-secondary-button" type="button" disabled={busy} onClick={() => void runTool("code_list_files", { relativePath: null })}><FileSearch size={15} />列出文件</button>
            <div><input value={query} maxLength={256} placeholder="搜索文本" onChange={(event) => setQuery(event.target.value)} /><button className="room-secondary-button" type="button" disabled={busy || !query.trim()} onClick={() => void runTool("code_search_text", { query, relativePath: null })}><Search size={15} />搜索</button></div>
            <button className="room-secondary-button" type="button" disabled={busy} onClick={() => void readGit("code_git_status")}><GitBranch size={15} />Git 状态</button>
            <button className="room-secondary-button" type="button" disabled={busy} onClick={() => void readGit("code_git_diff")}>Git 概览</button>
            <button className="room-secondary-button" type="button" disabled={busy} onClick={() => void loadTests()}>测试列表</button>
            {task.latestBackup && <button className="room-secondary-button" type="button" disabled={busy} onClick={() => void prepareRestore()}>恢复上次补丁</button>}
          </div>
        </>
      )}
      <p className="voice-settings-note" aria-live="polite">{message}</p>
      {result && <ToolResult result={result} onRead={readFile} disabled={busy || task?.status !== "active"} />}
      {patchDraft && task?.status === "active" && !proposal && <section className="code-agent-patch"><header><strong>补丁草稿 · {patchDraft.relativePath}</strong><span>当前仅支持替换已读取的 UTF-8 文本文件。</span></header><textarea value={patchDraft.replacement} onChange={(event) => setPatchDraft((current) => current && ({ ...current, replacement: event.target.value }))} /><div className="code-agent-model-request"><strong>让 Agent 建议修改</strong><textarea value={modelInstruction} maxLength={2000} placeholder="描述你想如何修改当前文件" onChange={(event) => setModelInstruction(event.target.value)} /><label><input type="checkbox" checked={allowCodeProvider} onChange={(event) => setAllowCodeProvider(event.target.checked)} />我确认将当前文件内容和这条请求发送给 Agent 执行模型路由。</label><button className="room-secondary-button" type="button" disabled={busy || !allowCodeProvider || !modelInstruction.trim()} onClick={() => void requestModelPatch()}>生成模型建议</button></div><footer><button className="room-primary-button" type="button" disabled={busy || patchDraft.replacement === patchDraft.expectedContent} onClick={() => void preparePatch()}>生成手动补丁预览</button></footer></section>}
      {proposal && <section className="code-agent-patch code-agent-patch--preview"><header><strong>等待一次性确认 · {proposal.relativePath}</strong><span>若文件已变化、令牌无效或任务取消，本次写入会被拒绝。</span></header><div><pre>{proposal.expectedContent}</pre><pre>{proposal.replacement}</pre></div><footer><button className="room-secondary-button" type="button" disabled={busy} onClick={() => setProposal(null)}>放弃</button><button className="room-primary-button" type="button" disabled={busy} onClick={() => void applyPatch()}>确认写入此补丁</button></footer></section>}
      {tests.length > 0 && <section className="code-agent-tests"><header><strong>仓库声明测试</strong><span>不会执行任意 Shell；每次运行均需一次性确认。</span></header><ul>{tests.map((test) => <li key={test.id}><code>{test.label}</code><button className="room-secondary-button" type="button" disabled={busy} onClick={() => void prepareTest(test.id)}>准备执行</button></li>)}</ul></section>}
      {testProposal && <section className="code-agent-tests code-agent-tests--confirm"><strong>确认运行：{testProposal.label}</strong><p>运行上限 {testProposal.timeoutSeconds} 秒。它会启动仓库声明的测试，可能读取项目依赖和生成临时构建产物。</p><footer><button className="room-secondary-button" type="button" disabled={busy} onClick={() => setTestProposal(null)}>取消</button><button className="room-primary-button" type="button" disabled={busy} onClick={() => void runTest()}>确认运行测试</button></footer></section>}
      {testResult && <section className="code-agent-result"><strong>{testResult.label} · {testResult.success ? "通过" : "未通过"}{testResult.truncated ? "（输出已截断）" : ""}</strong><pre>{testResult.output || "测试没有输出。"}</pre></section>}
      {task && <section className="code-agent-audit"><strong>当前任务审计</strong><p>审计仅记录工具、相对路径和结果摘要，不记录文件正文或搜索词。</p><ol>{[...task.audit].reverse().map((entry) => <li key={`${entry.atMs}-${entry.tool}-${entry.detail}`}><span className={`code-agent-audit__outcome code-agent-audit__outcome--${entry.outcome}`}>{entry.outcome}</span><b>{toolLabels[entry.tool]}</b>{entry.relativePath && <code>{entry.relativePath}</code>}<em>{entry.detail}</em></li>)}</ol></section>}
    </section>
  );
}

function ToolResult({ result, onRead, disabled }: { result: WorkerResponse; onRead: (path: string) => void; disabled: boolean }) {
  if (result.kind === "files") return <section className="code-agent-result"><strong>文件列表{result.truncated ? "（已截断）" : ""}</strong><ul>{result.entries.map((entry) => <li key={entry.relativePath}>{entry.isDirectory ? <span>目录</span> : <button type="button" disabled={disabled} onClick={() => onRead(entry.relativePath)}>{entry.relativePath}</button>}{entry.isDirectory && entry.relativePath}</li>)}</ul></section>;
  if (result.kind === "matches") return <section className="code-agent-result"><strong>搜索结果{result.truncated ? "（已截断）" : ""}</strong><ul>{result.matches.map((match) => <li key={`${match.relativePath}-${match.line}`}><button type="button" disabled={disabled} onClick={() => onRead(match.relativePath)}>{match.relativePath}:{match.line}</button><code>{match.text}</code></li>)}</ul></section>;
  if (result.kind === "git_output") return <section className="code-agent-result"><strong>Git 信息{result.truncated ? "（已截断）" : ""}</strong><pre>{result.output || "工作区没有可显示的变更。"}</pre></section>;
  return <section className="code-agent-result"><strong>{result.relativePath}</strong><pre>{result.content}</pre></section>;
}
