const MOTION_LABELS: Record<string, string> = {
  cover_blush: "掩饰羞意",
  look_away: "移开视线",
  nod: "轻轻点头",
  pout: "有点不满",
  puff_cheek: "鼓起脸颊",
  raise_chin: "得意地扬起下巴",
  shake_head: "轻轻摇头",
  smile_proud: "露出得意的笑容",
  tilt_head: "轻轻歪头",
  wink: "轻轻眨眼",
};

export const localizedMotionLabel = (motion: string) => {
  const firstMotion = motion.split(",").map((item) => item.trim()).find(Boolean) ?? "none";
  if (firstMotion === "none") return "";
  return MOTION_LABELS[firstMotion] ?? "动作变化";
};
