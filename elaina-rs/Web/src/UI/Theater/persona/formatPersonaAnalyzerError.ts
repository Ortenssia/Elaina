export function formatPersonaAnalyzerError(raw: string): {
  message: string;
  rawDetail?: string;
} {
  const trimmed = raw.trim();
  if (!trimmed) return { message: "" };

  const normalized = trimmed.replace(/^Error:\s*/i, "").trim();
  let actorPrefix = "";
  let body = normalized;
  const actorMatch = normalized.match(/^(actor_[^\s:：]+)\s*[:：]\s*([\s\S]+)$/);
  if (actorMatch) {
    const rawActorId = actorMatch[1].replace(/^actor_/, "").trim();
    actorPrefix = rawActorId ? `角色「${rawActorId}」：` : "";
    body = actorMatch[2].trim();
  }

  let friendly: string | null = null;
  if (
    /invalid living_mind_four JSON|invalid living_mind_four payload schema|key must be a string|trailing comma|EOF while parsing|expected value at line|expected `:` at line|control character.*while parsing/i.test(
      body,
    )
  ) {
    friendly = "模型返回的意识 JSON 格式不规范，本次已跳过（重试即可恢复）";
  } else if (/exceeds maximum length/i.test(body)) {
    friendly = "模型单条描述超出长度上限，已自动拦截（重试即可恢复）";
  } else if (/exceeds maximum item count|exceeds cap/i.test(body)) {
    friendly = "模型单次返回的条目数超出上限，已自动拦截";
  } else if (/stale or mismatched source_fingerprint/i.test(body)) {
    friendly = "推演期间剧情已发生变化，本次旧结果已跳过，请重新推演";
  } else if (/stale base_revision/i.test(body)) {
    friendly = "心智档案版本已更新，本次旧推演结果已跳过";
  } else if (/unknown or invalidated evidence_id/i.test(body)) {
    friendly = "推演引用了已失效或不存在的剧情依据，本次结果未写入";
  } else if (/empty analyzer response/i.test(body)) {
    friendly = "模型本次返回了空内容，未更新档案";
  } else if (
    /missing required|JSON root must be an object|does not contain a JSON object/i.test(body)
  ) {
    friendly = "模型返回格式不符合结构化要求，本次未写入档案";
  } else if (/player profiling is forbidden/i.test(body)) {
    friendly = "推演尝试写入玩家侧写，已按规则拦截";
  } else if (/unresolved sync conflict/i.test(body)) {
    friendly = "分支同步存在未解决冲突，请先完成同步后再推演";
  } else if (/unauthorized privileged op|analyzer cannot invalidate evidence/i.test(body)) {
    friendly = "模型尝试执行受限操作，已自动拦截";
  }

  if (!friendly) {
    return { message: trimmed };
  }
  const message = `${actorPrefix}${friendly}`;
  return message !== trimmed ? { message, rawDetail: trimmed } : { message };
}
