// Optional Motion integration. Zero animations are scheduled on import.
// Call from a user-visible Zeus-owned UI transition only, never over web video.
import { animate } from "motion";

export function enterGlassSurface(element: HTMLElement) {
  if (globalThis.matchMedia?.("(prefers-reduced-motion: reduce)").matches) {
    return undefined;
  }
  return animate(
    element,
    { opacity: [0, 1], transform: ["translateY(4px)", "translateY(0px)"] },
    { duration: 0.16, ease: "easeOut" },
  );
}
