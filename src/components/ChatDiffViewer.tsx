import { memo, useMemo } from "react";
import { Diff, Hunk, parseDiff, type FileData } from "react-diff-view";
import "react-diff-view/style/index.css";

type ChatDiffViewerProps = {
  title: string;
  diff: string;
};

// Hermes 在 tool.complete 里下发统一 diff 文本（写入前快照对比生成）。
// 解析失败时降级为原始文本，绝不让一段异常 diff 影响聊天渲染。
export const ChatDiffViewer = memo(function ChatDiffViewer({ title, diff }: ChatDiffViewerProps) {
  const files = useMemo<FileData[]>(() => {
    try {
      return parseDiff(diff, { nearbySequences: "zip" });
    } catch {
      return [];
    }
  }, [diff]);

  return (
    <section className="chat-diff-viewer" aria-label={`代码改动：${title}`}>
      <header>{title}</header>
      {files.length === 0 ? (
        <pre className="chat-diff-viewer__raw">{diff}</pre>
      ) : (
        files.map((file, index) => (
          <Diff
            key={`${file.oldPath}-${file.newPath}-${index}`}
            viewType="unified"
            diffType={file.type}
            hunks={file.hunks}
          >
            {(hunks) => hunks.map((hunk) => <Hunk key={hunk.content} hunk={hunk} />)}
          </Diff>
        ))
      )}
    </section>
  );
});
