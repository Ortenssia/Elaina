export interface BubbleScrollTarget {
  scrollHeight: number;
  scrollTop: number;
}

export const followLatestBubbleText = (target: BubbleScrollTarget) => {
  target.scrollTop = target.scrollHeight;
};
