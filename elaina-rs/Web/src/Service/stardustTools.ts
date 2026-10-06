/** The built-in Stardust tools, in catalog order, as the settings show them. */
export const STARDUST_WEB_SEARCH_TOOL = "capability.stardust_web_search";
export const stardustBuiltInTools = [
  { id: "capability.stardust_time", name: "读取当前时间", description: "读取本机的当前时间。" },
  { id: "capability.stardust_list_sources", name: "列出工作台资料", description: "列出资料与知识库的名称和版本。" },
  { id: "capability.stardust_read_source", name: "读取资料文本", description: "读取一份资料的部分文本。" },
  { id: "capability.stardust_search_knowledge", name: "检索知识库", description: "在指定的知识库中检索片段。" },
  { id: "capability.stardust_read_webpage", name: "读取公开网页", description: "读取一个公开网页的有限内容。" },
  { id: STARDUST_WEB_SEARCH_TOOL, name: "搜索网页", description: "通过 DeepSeek 官方连接联网搜索。" },
] as const;
/** A tool's display name; ids may omit the `capability.` prefix. */
export const stardustToolName = (id: string, fallback?: string) =>
  stardustBuiltInTools.find((tool) => tool.id === (id.startsWith("capability.") ? id : `capability.${id}`))?.name ?? fallback ?? "工具";
