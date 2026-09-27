import { useState } from "react";

export const useCompanionExpressionController = () => {
  const [mascotMood, setMascotMood] = useState("Normal");
  const [motionGroup, setMotionGroup] = useState("Idle");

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
    motionGroup,
    setMotionGroup,
    applyExpressionChange,
  };
};
