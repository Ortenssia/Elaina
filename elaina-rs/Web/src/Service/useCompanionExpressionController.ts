import { useCallback, useState } from "react";

export const useCompanionExpressionController = () => {
  const [mascotMood, setMascotMood] = useState("Normal");
  const [motion, setMotion] = useState({ name: "Idle", revision: 0 });
  const setMotionGroup = useCallback((name: string) => {
    setMotion(current => ({ name, revision: current.revision + 1 }));
  }, []);

  const applyExpressionChange = (change: {
    mood?: string;
    expression?: string;
    action?: string;
  }) => {
    if (change.mood) setMascotMood(change.mood);
    if (change.expression) setMotionGroup(`expr_${change.expression}`);
    if (change.action && change.action !== "none") setMotionGroup(`action_${change.action}`);
  };

  return {
    mascotMood,
    setMascotMood,
    motionGroup: motion.name,
    motionRevision: motion.revision,
    setMotionGroup,
    applyExpressionChange,
  };
};
