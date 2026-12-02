export const shouldArmLongHoverGreeting = (
  windowHovered: boolean,
  greetingShown: boolean,
): boolean => windowHovered && !greetingShown;
