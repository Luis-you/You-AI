import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  Archive,
  Download,
  Pencil,
  RefreshCw,
  Search,
  Trash2,
  X,
} from "lucide-react";
import { type FormEvent, useCallback, useEffect, useMemo, useState } from "react";

type MemoryRecord = {
  id: string;
  memoryType: "episodic" | "semantic" | "procedural" | "relationship";
  content: string;
  subject: string;
  sensitivity: "normal" | "sensitive" | "restricted";
  validFrom: string;
  updatedAt: string;
};

type MemoryDeletionReceipt = {
  deletedItemCount: number;
  deletedVersionCount: number;
  cleanupWarning: string | null;
};

type MemoryExportResult = {
  path: string;
  memoryCount: number;
};

type MemoryIndexRebuildResult = { indexedCount: number };
type MemoryExtractionStatus = {
  decision: "accepted" | "rejected_sensitive" | "rejected_policy" | "rejected_duplicate" | "rejected_invalid" | "failed";
  reasonCode: string;
  extractor: string;
  createdAt: string;
};
type MemoryAction = "correct" | "delete" | "export" | "rebuild" | null;

const memoryTypeLabels: Record<MemoryRecord["memoryType"], string> = {
  episodic: "经历",
  semantic: "偏好与事实",
  procedural: "习惯与方法",
  relationship: "关系",
};

const sensitivityLabels: Record<MemoryRecord["sensitivity"], string> = {
  normal: "普通",
  sensitive: "敏感",
  restricted: "受限",
};

function errorMessage(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

function displayTime(value: string) {
  const timestamp = Date.parse(value);
  if (Number.isNaN(timestamp)) return value;
  return new Intl.DateTimeFormat("zh-CN", {
    month: "numeric",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(timestamp);
}

function extractionStatusMessage(status: MemoryExtractionStatus | null, memoryCount: number) {
  const count = memoryCount > 0 ? `当前共 ${memoryCount} 条。` : "当前还没有可管理的长期记忆。";
  if (!status) return count;

  switch (status.reasonCode) {
    case "accepted":
      return `最近一次对话已生成长期记忆。${count}`;
    case "duplicate":
      return `最近一次候选与已有记忆重复，没有新增。${count}`;
    case "no_candidate":
      return `最近一次对话没有足够稳定的信息需要长期保存。${count}`;
    case "candidate_low_confidence":
      return `最近一次候选未达到长期记忆阈值，没有保存。${count}`;
    case "sensitive_source":
    case "sensitive_candidate":
      return `最近一次候选涉及敏感信息，已在本机拒绝保存。${count}`;
    case "explicit_private":
      return `最近一次对话包含“不保存”指令，未生成长期记忆。${count}`;
    case "provider_configuration_failed":
      return `记忆提炼路由尚未配置完整，请检查模型编队。${count}`;
    case "provider_request_failed":
      return `最近一次记忆提炼请求失败，请检查记忆路由或稍后重试。${count}`;
    default:
      return status.decision === "failed"
        ? `最近一次记忆提炼未完成。${count}`
        : `最近一次候选未通过长期记忆规则。${count}`;
  }
}

export function MemoryManager() {
  const nativeRuntime = isTauri();
  const [memories, setMemories] = useState<MemoryRecord[]>([]);
  const [query, setQuery] = useState("");
  const [message, setMessage] = useState("正在读取长期记忆…");
  const [isLoading, setIsLoading] = useState(false);
  const [action, setAction] = useState<MemoryAction>(null);
  const [editing, setEditing] = useState<MemoryRecord | null>(null);
  const [deleting, setDeleting] = useState<MemoryRecord | null>(null);
  const [draftSubject, setDraftSubject] = useState("");
  const [draftContent, setDraftContent] = useState("");

  const loadMemories = useCallback(async () => {
    if (!nativeRuntime) {
      setMemories([]);
      setMessage("浏览器预览无法读取本机记忆。");
      return;
    }

    setIsLoading(true);
    try {
      const [loaded, extractionStatus] = await Promise.all([
        invoke<MemoryRecord[]>("list_memories"),
        invoke<MemoryExtractionStatus | null>("get_memory_extraction_status").catch(() => null),
      ]);
      setMemories(loaded);
      setMessage(extractionStatusMessage(extractionStatus, loaded.length));
    } catch (error) {
      setMessage(errorMessage(error));
    } finally {
      setIsLoading(false);
    }
  }, [nativeRuntime]);

  useEffect(() => {
    void loadMemories();
  }, [loadMemories]);

  useEffect(() => {
    if (!nativeRuntime) return;

    let disposed = false;
    let stopListening: (() => void) | undefined;
    void listen("memory-updated", () => void loadMemories()).then((unlisten) => {
      if (disposed) {
        unlisten();
      } else {
        stopListening = unlisten;
      }
    });
    return () => {
      disposed = true;
      stopListening?.();
    };
  }, [loadMemories, nativeRuntime]);

  const filteredMemories = useMemo(() => {
    const normalizedQuery = query.trim().toLocaleLowerCase("zh-CN");
    if (!normalizedQuery) return memories;
    return memories.filter((memory) =>
      `${memory.subject}\n${memory.content}`
        .toLocaleLowerCase("zh-CN")
        .includes(normalizedQuery),
    );
  }, [memories, query]);
  const busy = isLoading || action !== null;

  const openEditor = (memory: MemoryRecord) => {
    setEditing(memory);
    setDraftSubject(memory.subject);
    setDraftContent(memory.content);
  };

  const saveCorrection = async (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!editing || !nativeRuntime) return;

    setAction("correct");
    try {
      await invoke<MemoryRecord>("correct_memory", {
        input: {
          memoryId: editing.id,
          subject: draftSubject,
          content: draftContent,
        },
      });
      setEditing(null);
      await loadMemories();
      setMessage("记忆已纠正；新的语义索引会在后台补齐。");
    } catch (error) {
      setMessage(errorMessage(error));
    } finally {
      setAction(null);
    }
  };

  const confirmDelete = async () => {
    if (!deleting || !nativeRuntime) return;

    setAction("delete");
    try {
      const receipt = await invoke<MemoryDeletionReceipt>("hard_delete_memory", {
        input: { memoryId: deleting.id },
      });
      setDeleting(null);
      await loadMemories();
      setMessage(
        receipt.cleanupWarning ??
          `已彻底删除 ${receipt.deletedItemCount} 条记忆记录及 ${receipt.deletedVersionCount} 条修订。`,
      );
    } catch (error) {
      setMessage(errorMessage(error));
    } finally {
      setAction(null);
    }
  };

  const exportMemories = async () => {
    if (!nativeRuntime) return;

    setAction("export");
    try {
      const result = await invoke<MemoryExportResult>("export_memories");
      setMessage(`已导出 ${result.memoryCount} 条记忆：${result.path}`);
    } catch (error) {
      setMessage(errorMessage(error));
    } finally {
      setAction(null);
    }
  };

  const rebuildIndex = async () => {
    if (!nativeRuntime) return;

    setAction("rebuild");
    setMessage("正在重建本地语义索引，完成前请保持窗口开启…");
    try {
      const result = await invoke<MemoryIndexRebuildResult>("rebuild_memory_index");
      await loadMemories();
      setMessage(`本地语义索引已重建，已重新处理 ${result.indexedCount} 条记忆。`);
    } catch (error) {
      setMessage(errorMessage(error));
    } finally {
      setAction(null);
    }
  };

  return (
    <>
      <header className="room-heading room-heading--compact">
        <span className="room-heading__eyebrow">长期记忆</span>
        <h1>阿洛娜记住了什么。</h1>
        <p>这里显示当前会参与对话的长期记忆。你可以随时改正、导出，或让她彻底忘记。</p>
      </header>

      <section className="memory-toolbar" aria-label="记忆管理工具">
        <label className="memory-search">
          <Search size={16} aria-hidden="true" />
          <input
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="搜索主题或内容"
            type="search"
          />
        </label>
        <div className="memory-toolbar__actions">
          <button
            className="room-secondary-button"
            type="button"
            disabled={busy}
            onClick={() => void loadMemories()}
          >
            <RefreshCw className={isLoading ? "spin" : undefined} size={15} aria-hidden="true" />
            刷新列表
          </button>
          <button
            className="room-secondary-button"
            type="button"
            disabled={busy || memories.length === 0}
            onClick={() => void exportMemories()}
          >
            <Download size={15} aria-hidden="true" />
            导出 JSON
          </button>
          <button
            className="room-secondary-button"
            type="button"
            disabled={busy}
            onClick={() => void rebuildIndex()}
          >
            <RefreshCw className={action === "rebuild" ? "spin" : undefined} size={15} aria-hidden="true" />
            重建索引
          </button>
        </div>
      </section>

      <p className="memory-status" aria-live="polite">
        {isLoading && <RefreshCw className="spin" size={14} aria-hidden="true" />}
        {message}
      </p>

      <section className="memory-list" aria-label="当前有效记忆">
        {filteredMemories.map((memory) => (
          <article className="memory-entry" key={memory.id}>
            <div className="memory-entry__meta">
              <span>{memoryTypeLabels[memory.memoryType]}</span>
              <span>{sensitivityLabels[memory.sensitivity]}</span>
              <time dateTime={memory.updatedAt}>更新于 {displayTime(memory.updatedAt)}</time>
            </div>
            <h2>{memory.subject}</h2>
            <p>{memory.content}</p>
            <div className="memory-entry__actions">
              <button
                className="memory-action"
                type="button"
                disabled={busy}
                onClick={() => openEditor(memory)}
              >
                <Pencil size={15} aria-hidden="true" />
                改正
              </button>
              <button
                className="memory-action memory-action--danger"
                type="button"
                disabled={busy}
                onClick={() => setDeleting(memory)}
              >
                <Trash2 size={15} aria-hidden="true" />
                彻底删除
              </button>
            </div>
          </article>
        ))}
      </section>

      {!isLoading && filteredMemories.length === 0 && (
        <section className="memory-empty">
          <span><Archive size={21} aria-hidden="true" /></span>
          <h2>{query.trim() ? "没有找到这条记忆" : "她还没有需要保存的事"}</h2>
          <p>{query.trim() ? "换一个词试试，或清空搜索。" : "当对话中出现明确、长期且非敏感的偏好或事实后，它会在这里出现。"}</p>
        </section>
      )}

      {editing && (
        <div className="memory-dialog-backdrop" role="presentation">
          <form className="memory-dialog" onSubmit={saveCorrection} aria-labelledby="memory-correct-title">
            <button className="memory-dialog__close" type="button" aria-label="关闭改正记忆" onClick={() => setEditing(null)} disabled={busy}>
              <X size={17} aria-hidden="true" />
            </button>
            <span className="memory-dialog__icon"><Pencil size={19} aria-hidden="true" /></span>
            <h2 id="memory-correct-title">改正这条记忆</h2>
            <p>原记录会保留为历史版本，不再参与之后的对话召回。</p>
            <label>
              <span>主题</span>
              <input value={draftSubject} maxLength={256} onChange={(event) => setDraftSubject(event.target.value)} autoFocus />
            </label>
            <label>
              <span>内容</span>
              <textarea value={draftContent} maxLength={8000} rows={5} onChange={(event) => setDraftContent(event.target.value)} />
            </label>
            <div className="memory-dialog__actions">
              <button className="room-secondary-button" type="button" onClick={() => setEditing(null)} disabled={busy}>取消</button>
              <button className="room-primary-button" type="submit" disabled={busy || !draftSubject.trim() || !draftContent.trim()}>
                {action === "correct" && <RefreshCw className="spin" size={15} aria-hidden="true" />}
                保存改正
              </button>
            </div>
          </form>
        </div>
      )}

      {deleting && (
        <div className="memory-dialog-backdrop" role="presentation">
          <section className="memory-dialog memory-dialog--danger" role="dialog" aria-modal="true" aria-labelledby="memory-delete-title">
            <button className="memory-dialog__close" type="button" aria-label="关闭删除确认" onClick={() => setDeleting(null)} disabled={busy}>
              <X size={17} aria-hidden="true" />
            </button>
            <span className="memory-dialog__icon"><AlertTriangle size={19} aria-hidden="true" /></span>
            <h2 id="memory-delete-title">彻底忘记这件事？</h2>
            <p>“{deleting.subject}”及其全部改正历史、关键词和语义索引都会被永久清除，无法恢复。</p>
            <p className="memory-dialog__note">聊天记录不会被删除。</p>
            <div className="memory-dialog__actions">
              <button className="room-secondary-button" type="button" onClick={() => setDeleting(null)} disabled={busy}>保留记忆</button>
              <button className="memory-danger-button" type="button" disabled={busy} onClick={() => void confirmDelete()}>
                {action === "delete" && <RefreshCw className="spin" size={15} aria-hidden="true" />}
                确认彻底删除
              </button>
            </div>
          </section>
        </div>
      )}
    </>
  );
}
