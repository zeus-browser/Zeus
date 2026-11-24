/** Native Zeus UI control state. Only the trusted browser frame imports this;
 * page WebViews never receive these values or the ability to change them. */
const prefix = "zeus.native.v1";

function clampScale(value: unknown): number {
  const number = Number(value);
  return Number.isFinite(number)
    ? Math.round(Math.max(0.8, Math.min(1.25, number)) * 100) / 100
    : 1;
}

class NativeAppearance {
  // The owner approved Olympian v1.5 as the default, not an opt-in theme.
  readonly design = "olympian-v1.5";
  motion = $state(true);
  reduced = $state(false);
  scale = $state(1);

  init(): () => void {
    const media = window.matchMedia("(prefers-reduced-motion: reduce)");
    const update = () => {
      this.reduced = media.matches;
    };
    update();
    media.addEventListener("change", update);
    try {
      this.motion = window.localStorage.getItem(`${prefix}.motion`) !== "off";
      this.scale = clampScale(window.localStorage.getItem(`${prefix}.scale`) ?? 1);
    } catch {
      // Memory-only settings are still usable when private storage is blocked.
    }
    return () => media.removeEventListener("change", update);
  }

  get effectiveMotion(): boolean {
    return this.motion && !this.reduced;
  }

  setMotion(value: boolean): void {
    this.motion = value;
    try {
      window.localStorage.setItem(`${prefix}.motion`, value ? "on" : "off");
    } catch {
      /* optional */
    }
  }

  setScale(value: number): void {
    this.scale = clampScale(value);
    try {
      window.localStorage.setItem(`${prefix}.scale`, String(this.scale));
    } catch {
      /* optional */
    }
  }
}

export const zeusNativeAppearance = new NativeAppearance();
