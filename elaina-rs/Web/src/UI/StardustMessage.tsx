import { useMemo, useState, type ReactNode } from "react";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
import rehypeHighlight from "rehype-highlight";
import type { PluggableList } from "unified";
import type { StardustChatDisplay } from "../Service/stardustWorkspaceTypes";
import "katex/dist/katex.min.css";
import "./StardustMessage.css";

interface Tree { type: string; value?: string; properties?: { className?: string[] }; children?: Tree[] }
const plain = (node: Tree): string => node.type === "text" ? node.value ?? "" : (node.children ?? []).map(plain).join("");
function linesOf(node: Tree) {
  const lines: ReactNode[][] = [[]]; let serial = 0;
  const visit = (current: Tree, classes: string[]) => {
    if (current.type !== "text") { for (const child of current.children ?? []) visit(child, [...classes, ...(current.properties?.className ?? [])]); return; }
    (current.value ?? "").split("\n").forEach((part, index) => {
      if (index) lines.push([]);
      if (part) lines[lines.length - 1].push(<span key={++serial} className={classes.join(" ")}>{part}</span>);
    });
  };
  visit(node, []);
  if (lines.length > 1 && lines[lines.length - 1].length === 0) lines.pop();
  return lines;
}
function CodeBlock({ tree, display }: { tree: Tree; display: StardustChatDisplay }) {
  const [notice, setNotice] = useState("");
  const lines = useMemo(() => linesOf(tree), [tree]);
  const language = tree.properties?.className?.find((name) => name.startsWith("language-"))?.slice(9) ?? "代码";
  return <div className="stardust-code-block" data-code-wrap={display.codeWrap}>
    <div className="stardust-code-toolbar"><span>{language}</span><button type="button" onClick={() => { void navigator.clipboard.writeText(plain(tree).replace(/\n$/, "")).then(() => setNotice("已复制代码"), () => setNotice("复制失败，请手动选择代码")); }}>复制代码</button><span role="status">{notice}</span></div>
    <pre className={display.codeWrap ? "wrap-code" : "scroll-code"}><code>{lines.map((line, index) => <span data-code-line key={index} className="stardust-code-line">{display.codeLineNumbers && <span className="stardust-code-number" aria-hidden="true">{index + 1}</span>}<span className="stardust-code-content">{line.length ? line : "\u200b"}</span></span>)}</code></pre>
  </div>;
}
export default function StardustMessage({ text, display }: { text: string; display: StardustChatDisplay }) {
  const remark = useMemo(() => display.mathEnabled ? [remarkGfm, remarkMath] : [remarkGfm], [display.mathEnabled]);
  const rehype = useMemo<PluggableList>(() => {
    const plugins: PluggableList = [];
    if (display.mathEnabled) plugins.push([rehypeKatex, { trust: false, strict: "ignore", throwOnError: false, maxExpand: 1000 }]);
    if (display.codeHighlight) plugins.push([rehypeHighlight, { detect: false }]);
    return plugins;
  }, [display.mathEnabled, display.codeHighlight]);
  const style = { fontSize: `${display.fontSize}px`, lineHeight: display.lineHeight, fontFamily: display.fontFamily === "mono" ? "ui-monospace, monospace" : display.fontFamily === "serif" ? "ui-serif, serif" : "system-ui, sans-serif" };
  return <div className={`stardust-message ${display.renderMode === "plain" ? "whitespace-pre-wrap" : ""}`} style={style} data-stardust-message-format={display.renderMode}>
    {display.renderMode === "plain" ? text : <Markdown skipHtml remarkPlugins={remark} rehypePlugins={rehype}
      urlTransform={(url) => /^(https?:|mailto:)/i.test(url) || /^#[^\s]*$/.test(url) ? url : ""}
      components={{
        pre: ({ node }) => <CodeBlock tree={(node?.children[0] ?? { type: "text", value: "" }) as Tree} display={display} />,
        a: ({ children, href }) => href ? <a href={href} target="_blank" rel="noopener noreferrer">{children}</a> : <span>{children}</span>,
        img: ({ src, alt }) => src ? <a href={src} target="_blank" rel="noopener noreferrer">图片链接{alt ? `：${alt}` : ""}</a> : <span>{alt ?? "图片"}</span>,
      }}>{text}</Markdown>}
  </div>;
}
