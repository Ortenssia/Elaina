import { useMemo, useState, type ReactNode } from "react";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import rehypeKatex from "rehype-katex";
import rehypeHighlight from "rehype-highlight";
import type { PluggableList } from "unified";
import type { StardustChatDisplay } from "../Service/stardustWorkspaceTypes";
import type { StardustResourceExcerpt } from "../Service/stardustResourceTypes";
import { citationNumbers, splitCitations } from "../Service/stardustCitations";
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
/** Cited excerpts an answer may refer to and how to open one. */
export interface StardustMessageCitations {
  known: ReadonlyMap<string, StardustResourceExcerpt>;
  open: (excerpt: StardustResourceExcerpt) => void;
}
interface MdNode { type: string; value?: string; url?: string; children?: MdNode[] }
const CITATION = "#stardust-citation:";
/** A remark step that turns bracketed citation ids into numbered `#stardust-citation:` links. */
function remarkCitations(known: ReadonlyMap<string, unknown>, numbers: ReadonlyMap<string, number>) {
  const visit = (node: MdNode) => {
    if (!node.children) return;
    node.children = node.children.flatMap((child): MdNode[] => {
      if (child.type === "text") {
        return splitCitations(child.value ?? "", known).flatMap((part): MdNode[] => typeof part === "string" ? [{ type: "text", value: part }]
          : part.ids.map((id) => ({ type: "link", url: CITATION + encodeURIComponent(id), children: [{ type: "text", value: String(numbers.get(id)) }] })));
      }
      if (!["code", "inlineCode", "link", "linkReference"].includes(child.type)) visit(child);
      return [child];
    });
  };
  return () => (tree: MdNode) => { visit(tree); };
}
function CitationChip({ excerpt, number, open }: { excerpt: StardustResourceExcerpt; number: number; open: (excerpt: StardustResourceExcerpt) => void }) {
  return <button type="button" className="stardust-citation" data-stardust-citation={excerpt.citationId} title={`${excerpt.displayName} · v${excerpt.source.revision}`}
    aria-label={`引用 ${number}：${excerpt.displayName}`} onClick={() => open(excerpt)}>{number}</button>;
}
export default function StardustMessage({ text, display, citations }: { text: string; display: StardustChatDisplay; citations?: StardustMessageCitations }) {
  const numbers = useMemo(() => citations ? citationNumbers(text, citations.known) : null, [text, citations]);
  const remark = useMemo<PluggableList>(() => {
    const plugins: PluggableList = display.mathEnabled ? [remarkGfm, remarkMath] : [remarkGfm];
    if (citations && numbers?.size) plugins.push(remarkCitations(citations.known, numbers));
    return plugins;
  }, [display.mathEnabled, citations, numbers]);
  const rehype = useMemo<PluggableList>(() => {
    const plugins: PluggableList = [];
    if (display.mathEnabled) plugins.push([rehypeKatex, { trust: false, strict: "ignore", throwOnError: false, maxExpand: 1000 }]);
    if (display.codeHighlight) plugins.push([rehypeHighlight, { detect: false }]);
    return plugins;
  }, [display.mathEnabled, display.codeHighlight]);
  const style = { fontSize: `${display.fontSize}px`, lineHeight: display.lineHeight, fontFamily: display.fontFamily === "mono" ? "ui-monospace, monospace" : display.fontFamily === "serif" ? "ui-serif, serif" : "system-ui, sans-serif" };
  return <div className={`stardust-message ${display.renderMode === "plain" ? "whitespace-pre-wrap" : ""}`} style={style} data-stardust-message-format={display.renderMode}>
    {display.renderMode === "plain" ? (citations && numbers?.size ? splitCitations(text, citations.known).map((part, index) => typeof part === "string" ? part
      : part.ids.map((id) => <CitationChip key={`${index}:${id}`} excerpt={citations.known.get(id)!} number={numbers.get(id)!} open={citations.open} />)) : text)
      : <Markdown skipHtml remarkPlugins={remark} rehypePlugins={rehype}
      urlTransform={(url) => /^(https?:|mailto:)/i.test(url) || /^#[^\s]*$/.test(url) ? url : ""}
      components={{
        pre: ({ node }) => <CodeBlock tree={(node?.children[0] ?? { type: "text", value: "" }) as Tree} display={display} />,
        a: ({ children, href }) => {
          const excerpt = href?.startsWith(CITATION) ? citations?.known.get(decodeURIComponent(href.slice(CITATION.length))) : undefined;
          if (excerpt && citations) return <CitationChip excerpt={excerpt} number={numbers?.get(excerpt.citationId) ?? 0} open={citations.open} />;
          return href ? <a href={href} target="_blank" rel="noopener noreferrer">{children}</a> : <span>{children}</span>;
        },
        img: ({ src, alt }) => src ? <a href={src} target="_blank" rel="noopener noreferrer">图片链接{alt ? `：${alt}` : ""}</a> : <span>{alt ?? "图片"}</span>,
      }}>{text}</Markdown>}
  </div>;
}
