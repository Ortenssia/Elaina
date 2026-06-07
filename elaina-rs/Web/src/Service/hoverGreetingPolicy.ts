export const shouldArmLongHoverGreeting = (
  windowHovered: boolean,
  showPlatform: boolean,
  greetingShown: boolean,
): boolean => windowHovered && !showPlatform && !greetingShown;
