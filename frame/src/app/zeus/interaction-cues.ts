/**
 * Browser-owned interaction cues. This intentionally does NOT play audio.
 *
 * A future opt-in sound adapter can subscribe to the typed UI intents.
 * Never expose the bus to website scripts or use web-page events as triggers.
 * Do not put tab titles, URLs, credentials or other personal content in cues.
 */
export type ZeusInteractionCue = "tab.open" | "tab.close" | "tab.select";

export type ZeusInteractionCueListener = (cue: ZeusInteractionCue) => void;

export function createZeusInteractionCueBus() {
  const listeners = new Set<ZeusInteractionCueListener>();
  return {
    subscribe(listener: ZeusInteractionCueListener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    emit(cue: ZeusInteractionCue) {
      for (const listener of listeners) listener(cue);
    },
  };
}
