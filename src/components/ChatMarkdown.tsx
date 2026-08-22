import { Check, Copy } from "lucide-react";
import { useState, type ReactNode } from "react";

type ChatMarkdownProps = { content: string };

function renderInline(text: string, keyPrefix: string): ReactNode[] {
  return text.split(/(`[^`]*`|\*\*[^*]+\*\*)/g).filter(Boolean).map((part, index) => {
    const key = `${keyPrefix}-${index}`;
    if (part.startsWith("`") && part.endsWith("`")) {
      return <code key={key}>{part.slice(1, -1)}</code>;
    }
    if (part.startsWith("**") && part.endsWith("**")) {
      return <strong key={key}>{part.slice(2, -2)}</strong>;
    }
    return part;
  });
}

function CodeBlock({ language, content }: { language: string; content: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(content);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1_500);
    } catch {
      setCopied(false);
    }
  };
  return (
    <div className="chat-markdown-code">
      <button type="button" title="复制代码" aria-label="复制代码" onClick={() => void copy()}>
        {copied ? <Check size={13} aria-hidden="true" /> : <Copy size={13} aria-hidden="true" />}
        <span>{copied ? "已复制" : "复制"}</span>
      </button>
      <pre><code data-language={language || undefined}>{content}</code></pre>
    </div>
  );
}

// zen 网关上 deepseek 偶发把 DSML 工具调用标记以全角/半角竖线混写形式当普通文本泄漏，
// 渲染前剥掉这些对用户无意义的残留（含 invoke 标签）。
function stripDsmlResidue(content: string): string {
  return content
    .replace(/<\/?[｜|\s]*DSML[｜|\s]*[^>\n]*>/gi, "")
    .replace(/<\/?invoke[^>\n]*>/gi, "");
}

export function ChatMarkdown({ content }: ChatMarkdownProps) {
  const lines = stripDsmlResidue(content).replace(/\r\n?/g, "\n").split("\n");
  const blocks: ReactNode[] = [];
  let index = 0;

  while (index < lines.length) {
    const line = lines[index];
    if (!line.trim()) {
      index += 1;
      continue;
    }

    if (line.startsWith("```")) {
      const language = line.slice(3).trim();
      const code: string[] = [];
      index += 1;
      while (index < lines.length && !lines[index].startsWith("```")) {
        code.push(lines[index]);
        index += 1;
      }
      if (index < lines.length) index += 1;
      blocks.push(<CodeBlock key={`code-${blocks.length}`} language={language} content={code.join("\n")} />);
      continue;
    }

    const heading = /^(#{1,3})\s+(.+)$/.exec(line);
    if (heading) {
      const level = heading[1].length;
      const text = heading[2];
      const Tag = (`h${level}` as "h1" | "h2" | "h3");
      blocks.push(<Tag key={`heading-${blocks.length}`}>{renderInline(text, `heading-${blocks.length}`)}</Tag>);
      index += 1;
      continue;
    }

    const unordered = /^[-*+]\s+(.+)$/.exec(line);
    const ordered = /^\d+[.)]\s+(.+)$/.exec(line);
    if (unordered || ordered) {
      const isOrdered = Boolean(ordered);
      const items: string[] = [];
      const pattern = isOrdered ? /^\d+[.)]\s+(.+)$/ : /^[-*+]\s+(.+)$/;
      while (index < lines.length) {
        const match = pattern.exec(lines[index]);
        if (!match) break;
        items.push(match[1]);
        index += 1;
      }
      const List = isOrdered ? "ol" : "ul";
      blocks.push(
        <List key={`list-${blocks.length}`}>
          {items.map((item, itemIndex) => <li key={itemIndex}>{renderInline(item, `list-${blocks.length}-${itemIndex}`)}</li>)}
        </List>,
      );
      continue;
    }

    const paragraph: string[] = [];
    while (index < lines.length && lines[index].trim() && !lines[index].startsWith("```") && !/^(#{1,3})\s+/.test(lines[index]) && !/^([-*+]\s+|\d+[.)]\s+)/.test(lines[index])) {
      paragraph.push(lines[index]);
      index += 1;
    }
    blocks.push(
      <p key={`paragraph-${blocks.length}`}>
        {paragraph.map((part, paragraphIndex) => (
          <span key={paragraphIndex}>{paragraphIndex > 0 && <br />}{renderInline(part, `paragraph-${blocks.length}-${paragraphIndex}`)}</span>
        ))}
      </p>,
    );
  }

  return <>{blocks}</>;
}
