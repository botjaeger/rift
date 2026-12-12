// How the pane screen comes in when the tab row's ‹ or › replaces it: the previous tab from the
// left, the next from the right, so the motion matches the direction. With Reduce Motion it fades
// in instead (no sideways travel), as every page does then. Anything else (opened from a list, a
// notification) keeps the platform's push. Pure.

export type PaneAnimation = "default" | "fade" | "slide_from_left" | "slide_from_right";

export function paneAnimation(dir: string | undefined, reduceMotion = false): PaneAnimation {
  if (reduceMotion) return "fade";
  if (dir !== "prev" && dir !== "next") return "default";
  return dir === "prev" ? "slide_from_left" : "slide_from_right";
}
