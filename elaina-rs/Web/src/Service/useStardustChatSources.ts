import { useCallback, useEffect, useRef, useState } from "react";
import { commandBus } from "./commandBus";
import type { StardustKnowledgeRef, StardustKnowledgeSearch, StardustKnowledgeSummary, StardustResourceContent, StardustResourceRef, StardustResourceSummary } from "./stardustResourceTypes";

export function useStardustChatSources(topicId: string | undefined) {
  const [resources, setResources] = useState<StardustResourceSummary[]>([]), [collections, setCollections] = useState<StardustKnowledgeSummary[]>([]);
  const [attachmentRefs, setAttachmentRefs] = useState<StardustResourceRef[]>([]), [noteRefs, setNoteRefs] = useState<StardustResourceRef[]>([]), [knowledgeBaseRefs, setKnowledgeBaseRefs] = useState<StardustKnowledgeRef[]>([]);
  const [preview, setPreview] = useState<StardustResourceContent | null>(null), [searchPreview, setSearchPreview] = useState<StardustKnowledgeSearch | null>(null);
  const [searchPreviewQuery, setSearchPreviewQuery] = useState("");
  const [loading, setLoading] = useState(false), [previewing, setPreviewing] = useState(false), [message, setMessage] = useState("");
  const alive = useRef(true), generation = useRef(0), listRead = useRef(0), previewRead = useRef(0);
  const clear = useCallback(() => { setAttachmentRefs([]); setNoteRefs([]); setKnowledgeBaseRefs([]); setPreview(null); setSearchPreview(null); setSearchPreviewQuery(""); ++previewRead.current; setPreviewing(false); }, []);
  const reload = useCallback(async () => {
    const token = ++listRead.current, requestedGeneration = generation.current; setLoading(true); setMessage("");
    try {
      const [nextResources, nextCollections] = await Promise.all([commandBus.getStardustResources(), commandBus.getStardustKnowledgeBases()]);
      if (!alive.current || requestedGeneration !== generation.current || token !== listRead.current) return;
      setResources(nextResources.filter((item) => !item.deleted)); setCollections(nextCollections.filter((item) => !item.deleted));
    } catch (error) { if (alive.current && requestedGeneration === generation.current && token === listRead.current) setMessage(`引用来源读取失败：${String(error)}`); }
    finally { if (alive.current && requestedGeneration === generation.current && token === listRead.current) setLoading(false); }
  }, []);
  useEffect(() => { alive.current = true; ++generation.current; clear(); setMessage(""); if (topicId) void reload(); return () => { alive.current = false; ++generation.current; }; }, [topicId, clear, reload]);
  const previewResource = async (id: string, revision: number) => {
    const token = ++previewRead.current, requestedGeneration = generation.current; setPreviewing(true); setMessage(""); setPreview(null); setSearchPreview(null);
    try {
      const result = await commandBus.getStardustResourceContent(id, revision, resources.find((item) => item.id === id)?.kind === "image");
      if (!alive.current || requestedGeneration !== generation.current || token !== previewRead.current) return;
      if (result.resource.id !== id || result.revision.resourceId !== id || result.revision.revision !== revision) throw new Error("来源预览版本不匹配。");
      setPreview(result);
    } catch (error) { if (alive.current && requestedGeneration === generation.current && token === previewRead.current) setMessage(`来源预览失败：${String(error)}`); }
    finally { if (alive.current && requestedGeneration === generation.current && token === previewRead.current) setPreviewing(false); }
  };
  const previewKnowledge = async (id: string, revision: number, query: string) => {
    if (!query.trim()) return;
    const token = ++previewRead.current, requestedGeneration = generation.current; setPreviewing(true); setMessage(""); setPreview(null); setSearchPreview(null);
    try {
      const result = await commandBus.searchStardustKnowledgeBase(id, revision, query, 6);
      if (!alive.current || requestedGeneration !== generation.current || token !== previewRead.current) return;
      if (result.collection.id !== id || result.collection.expectedRevision !== revision || !["keyword", "hybrid"].includes(result.retrievalMode)) throw new Error("知识库预览版本不匹配。");
      setSearchPreview(result);
      setSearchPreviewQuery(query);
    } catch (error) { if (alive.current && requestedGeneration === generation.current && token === previewRead.current) setMessage(`检索预览失败：${String(error)}`); }
    finally { if (alive.current && requestedGeneration === generation.current && token === previewRead.current) setPreviewing(false); }
  };
  return { resources, collections, attachmentRefs, setAttachmentRefs, noteRefs, setNoteRefs, knowledgeBaseRefs, setKnowledgeBaseRefs,
    preview, searchPreview, searchPreviewQuery, loading, previewing, message, reload, previewResource, previewKnowledge, clear };
}
