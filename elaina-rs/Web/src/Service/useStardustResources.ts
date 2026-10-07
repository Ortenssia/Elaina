import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import { stardustResourceFileBase64 } from "./stardustResourceFile";
import type { StardustKnowledgeRecord, StardustKnowledgeSearch, StardustKnowledgeSummary, StardustResourceContent, StardustResourceRecord, StardustResourceRef, StardustResourceSummary } from "./stardustResourceTypes";

export function useStardustResources(onBusyChange?: (busy: boolean) => void) {
  const [resources, setResources] = useState<StardustResourceSummary[]>([]);
  const [collections, setCollections] = useState<StardustKnowledgeSummary[]>([]);
  const [file, setFile] = useState<File | null>(null);
  const [fileName, setFileName] = useState("");
  const [fileContent, setFileContent] = useState<StardustResourceContent | null>(null);
  const [noteContent, setNoteContent] = useState<StardustResourceContent | null>(null);
  const [noteTitle, setNoteTitle] = useState("");
  const [noteText, setNoteText] = useState("");
  const [knowledge, setKnowledge] = useState<StardustKnowledgeRecord | null>(null);
  const [knowledgeName, setKnowledgeName] = useState("");
  const [members, setMembers] = useState<StardustResourceRef[]>([]);
  const [query, setQuery] = useState("");
  const [searchResult, setSearchResult] = useState<StardustKnowledgeSearch | null>(null);
  const [searchedQuery, setSearchedQuery] = useState("");
  const [searching, setSearching] = useState(false);
  const [loading, setLoading] = useState(true);
  const [reading, setReading] = useState({ file: false, note: false, knowledge: false });
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const alive = useRef(true), generation = useRef(0), writeLock = useRef(false);
  const listRead = useRef(0), fileRead = useRef(0), noteRead = useRef(0), knowledgeRead = useRef(0), searchRead = useRef(0);
  const fileId = useRef(""), noteId = useRef(""), knowledgeId = useRef("");
  const imported = useRef<{ file: File; record: StardustResourceRecord } | null>(null);
  const isCurrent = (requestedGeneration: number) => alive.current && generation.current === requestedGeneration;

  const reloadLists = useCallback(async () => {
    const revision = ++listRead.current, requestedGeneration = generation.current;
    setLoading(true);
    try {
      const [nextResources, nextCollections] = await Promise.all([commandBus.getStardustResources(), commandBus.getStardustKnowledgeBases()]);
      if (!alive.current || generation.current !== requestedGeneration || revision !== listRead.current) return false;
      setResources(nextResources.filter((item) => !item.deleted));
      setCollections(nextCollections.filter((item) => !item.deleted));
      return true;
    } catch (error) {
      if (alive.current && generation.current === requestedGeneration && revision === listRead.current) setMessage(`来源列表读取失败：${String(error)}`);
      return false;
    } finally {
      if (alive.current && generation.current === requestedGeneration && revision === listRead.current) setLoading(false);
    }
  }, []);

  useEffect(() => {
    alive.current = true; ++generation.current; void reloadLists();
    return () => { alive.current = false; ++generation.current; onBusyChange?.(false); };
  }, [reloadLists, onBusyChange]);

  const selectFile = async (id: string, revision?: number) => {
    if (writeLock.current) return;
    fileId.current = id; setFileContent(null);
    const token = ++fileRead.current, requestedGeneration = generation.current;
    setReading((current) => ({ ...current, file: true }));
    try {
      const image = resources.find((item) => item.id === id)?.kind === "image";
      const content = await commandBus.getStardustResourceContent(id, revision, image);
      if (!isCurrent(requestedGeneration) || token !== fileRead.current || fileId.current !== id) return;
      if (content.resource.id !== id || content.revision.resourceId !== id || (revision !== undefined && content.revision.revision !== revision)) throw new Error("文件版本标识不匹配。");
      setFileContent(content);
    } catch (error) { if (isCurrent(requestedGeneration) && token === fileRead.current) setMessage(`文件读取失败：${String(error)}`); }
    finally { if (isCurrent(requestedGeneration) && token === fileRead.current) setReading((current) => ({ ...current, file: false })); }
  };
  const adoptNote = (content: StardustResourceContent) => {
    noteId.current = content.resource.id; setNoteContent(content); setNoteTitle(content.revision.displayName); setNoteText(content.text);
  };
  const selectNote = async (id: string, revision?: number) => {
    if (writeLock.current) return;
    noteId.current = id; setNoteContent(null);
    const token = ++noteRead.current, requestedGeneration = generation.current;
    setReading((current) => ({ ...current, note: true }));
    try {
      const content = await commandBus.getStardustResourceContent(id, revision);
      if (!isCurrent(requestedGeneration) || token !== noteRead.current || noteId.current !== id) return;
      if (content.resource.id !== id || content.resource.kind !== "note" || content.revision.resourceId !== id || (revision !== undefined && content.revision.revision !== revision)) throw new Error("笔记版本标识不匹配。");
      adoptNote(content);
    } catch (error) { if (isCurrent(requestedGeneration) && token === noteRead.current) setMessage(`笔记读取失败：${String(error)}`); }
    finally { if (isCurrent(requestedGeneration) && token === noteRead.current) setReading((current) => ({ ...current, note: false })); }
  };
  const newNote = () => {
    if (writeLock.current) return;
    ++noteRead.current; noteId.current = ""; setNoteContent(null); setNoteTitle(""); setNoteText(""); setMessage("");
    setReading((current) => ({ ...current, note: false }));
  };
  const adoptKnowledge = (record: StardustKnowledgeRecord) => {
    knowledgeId.current = record.id; setKnowledge(record); setKnowledgeName(record.name);
    setMembers(record.revisions.find((item) => item.revision === record.revision)?.members.map((item) => ({ ...item })) ?? []);
    setSearchResult(null); ++searchRead.current; setSearching(false);
  };
  const selectKnowledge = async (id: string) => {
    if (writeLock.current) return;
    knowledgeId.current = id; setKnowledge(null); setSearchResult(null); ++searchRead.current; setSearching(false);
    const token = ++knowledgeRead.current, requestedGeneration = generation.current;
    setReading((current) => ({ ...current, knowledge: true }));
    try {
      const record = await commandBus.getStardustKnowledgeBase(id);
      if (!isCurrent(requestedGeneration) || token !== knowledgeRead.current || knowledgeId.current !== id) return;
      if (record.id !== id || record.deleted) throw new Error("知识库标识不匹配或已删除。");
      adoptKnowledge(record);
    } catch (error) { if (isCurrent(requestedGeneration) && token === knowledgeRead.current) setMessage(`知识库读取失败：${String(error)}`); }
    finally { if (isCurrent(requestedGeneration) && token === knowledgeRead.current) setReading((current) => ({ ...current, knowledge: false })); }
  };
  const newKnowledge = () => {
    if (writeLock.current) return;
    ++knowledgeRead.current; knowledgeId.current = ""; setKnowledge(null); setKnowledgeName(""); setMembers([]); setSearchResult(null); setQuery("");
    ++searchRead.current; setSearching(false); setReading((current) => ({ ...current, knowledge: false })); setMessage("");
  };
  const mutate = async (action: (requestedGeneration: number) => Promise<void>) => {
    if (writeLock.current) return false;
    writeLock.current = true; onBusyChange?.(true); setBusy(true); setMessage("");
    const requestedGeneration = generation.current;
    try { await action(requestedGeneration); return true; }
    catch (error) { if (isCurrent(requestedGeneration)) setMessage(`${String(error)}。草稿和所选文件已保留；版本冲突时请重新读取后编辑。`); return false; }
    finally { writeLock.current = false; onBusyChange?.(false); if (isCurrent(requestedGeneration)) setBusy(false); }
  };
  const importFile = () => mutate(async (requestedGeneration) => {
    if (!file || !fileName.trim()) throw new Error("请选择文件并填写名称。");
    const record = imported.current?.file === file ? imported.current.record
      : await commandBus.importStardustResource(fileName.trim(), await stardustResourceFileBase64(file), file.type || undefined);
    if (!isCurrent(requestedGeneration)) return;
    if (!record.id || record.deleted || record.kind === "note") throw new Error("导入结果标识不匹配，请重新读取来源列表。");
    imported.current = { file, record };
    const listsRead = await reloadLists();
    let content: StardustResourceContent;
    try { content = await commandBus.getStardustResourceContent(record.id, record.currentRevision, record.kind === "image"); }
    catch (error) { throw new Error(`文件已保存，但预览读取失败：${String(error)}。再次点击导入会重试读取已保存的结果`); }
    if (!isCurrent(requestedGeneration)) return;
    if (content.resource.id !== record.id || content.revision.revision !== record.currentRevision) throw new Error("导入结果读取不匹配，请重新读取来源列表。");
    ++fileRead.current; fileId.current = record.id; setFileContent(content); setFile(null); imported.current = null; setFileName("");
    if (isCurrent(requestedGeneration) && listsRead) setMessage("文件已保存，预览显示已提取的内容。");
  });
  const saveNote = () => mutate(async (requestedGeneration) => {
    if (!noteTitle.trim() || !noteText.trim()) throw new Error("请填写笔记标题与正文。");
    if (reading.note || (noteId.current && !noteContent)) throw new Error("请先读取笔记。");
    const record = noteContent
      ? await commandBus.saveStardustNote(noteContent.resource.id, noteContent.revision.revision, noteTitle.trim(), noteText)
      : await commandBus.createStardustNote(noteTitle.trim(), noteText);
    if (!isCurrent(requestedGeneration)) return;
    if (!record.id || record.kind !== "note" || record.deleted || (noteContent && record.id !== noteContent.resource.id)) throw new Error("笔记保存结果标识不匹配。");
    noteId.current = record.id;
    const listsRead = await reloadLists();
    let content: StardustResourceContent;
    try { content = await commandBus.getStardustResourceContent(record.id, record.currentRevision); }
    catch (error) { throw new Error(`笔记已保存，但读取结果失败：${String(error)}。请从来源列表重新读取此笔记`); }
    if (!isCurrent(requestedGeneration)) return;
    if (content.resource.id !== record.id || content.revision.revision !== record.currentRevision || content.text !== noteText) throw new Error("笔记已写入，但读取结果不匹配，请重新读取。");
    ++noteRead.current; adoptNote(content); if (isCurrent(requestedGeneration) && listsRead) setMessage("笔记已保存为新版本。");
  });
  const deleteResource = (content: StardustResourceContent) => mutate(async (requestedGeneration) => {
    const record = await commandBus.deleteStardustResource(content.resource.id, content.resource.currentRevision);
    if (!isCurrent(requestedGeneration)) return;
    if (record.id !== content.resource.id || !record.deleted) throw new Error("来源未删除，请重新读取后重试。");
    if (fileId.current === record.id) { ++fileRead.current; fileId.current = ""; setFileContent(null); }
    if (noteId.current === record.id) { ++noteRead.current; noteId.current = ""; setNoteContent(null); setNoteTitle(""); setNoteText(""); }
    const listsRead = await reloadLists(); if (isCurrent(requestedGeneration) && listsRead) setMessage("来源已删除；已有对话的引用快照仍保留。知识库当前成员已同步移除。");
  });
  const saveKnowledge = () => mutate(async (requestedGeneration) => {
    if (!knowledgeName.trim()) throw new Error("请填写知识库名称。");
    if (reading.knowledge || (knowledgeId.current && !knowledge)) throw new Error("请先读取知识库。");
    const record = knowledge
      ? await commandBus.updateStardustKnowledgeBase(knowledge.id, knowledge.revision, knowledgeName.trim(), members)
      : await commandBus.createStardustKnowledgeBase(knowledgeName.trim(), members);
    if (!isCurrent(requestedGeneration)) return;
    const revision = record.revisions.find((item) => item.revision === record.revision);
    if (!record.id || record.deleted || record.name !== knowledgeName.trim() || (knowledge && (record.id !== knowledge.id || record.revision <= knowledge.revision))
      || !revision || revision.members.length !== members.length || revision.members.some((item) => !members.some((expected) => expected.id === item.id && expected.revision === item.revision))) throw new Error("知识库保存结果标识或成员版本不匹配。");
    ++knowledgeRead.current; adoptKnowledge(record); const listsRead = await reloadLists(); if (isCurrent(requestedGeneration) && listsRead) setMessage("知识库成员和版本已保存。");
  });
  const deleteKnowledge = () => mutate(async (requestedGeneration) => {
    if (!knowledge) return;
    const record = await commandBus.deleteStardustKnowledgeBase(knowledge.id, knowledge.revision);
    if (!isCurrent(requestedGeneration)) return;
    if (record.id !== knowledge.id || !record.deleted) throw new Error("知识库未删除，请重新读取后重试。");
    ++knowledgeRead.current; ++searchRead.current; knowledgeId.current = ""; setKnowledge(null); setKnowledgeName(""); setMembers([]); setSearchResult(null); setSearching(false);
    const listsRead = await reloadLists(); if (isCurrent(requestedGeneration) && listsRead) setMessage("知识库已删除，已有对话的引用快照仍保留。");
  });
  const search = async () => {
    if (!knowledge || !query.trim() || writeLock.current) return;
    const token = ++searchRead.current, requestedGeneration = generation.current, id = knowledge.id, revision = knowledge.revision;
    setSearching(true); setMessage("");
    try {
      const result = await commandBus.searchStardustKnowledgeBase(id, revision, query, 6);
      if (!isCurrent(requestedGeneration) || token !== searchRead.current || knowledgeId.current !== id) return;
      if (result.collection.id !== id || result.collection.expectedRevision !== revision || !["keyword", "hybrid"].includes(result.retrievalMode)) throw new Error("检索结果版本不匹配。");
      setSearchResult(result);
      setSearchedQuery(query);
    } catch (error) { if (isCurrent(requestedGeneration) && token === searchRead.current) setMessage(`检索失败：${String(error)}`); }
    finally { if (isCurrent(requestedGeneration) && token === searchRead.current) setSearching(false); }
  };
  const selectUpload = (next: File | null) => { if (!writeLock.current) { imported.current = null; setFile(next); setFileName(next?.name ?? ""); } };
  return { resources, collections, file, fileName, setFileName, selectUpload, fileContent, noteContent, noteTitle, setNoteTitle, noteText, setNoteText,
    knowledge, knowledgeName, setKnowledgeName, members, setMembers, query, setQuery, searchResult, searchedQuery, searching, loading, reading, busy, message,
    reloadLists, selectFile, selectNote, newNote, selectKnowledge, newKnowledge, importFile, saveNote, deleteResource, saveKnowledge, deleteKnowledge, search };
}
