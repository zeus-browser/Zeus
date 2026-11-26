(command, sequence, expectedToken, delta, expiresAt) => {
  // A queued renderer command may arrive after a different document loaded.
  // The native host separately attests the Source, partition and document epoch.
  if (
    ![
      "http://127.0.0.1:18718/control-scroll",
      "http://localhost:18718/control-scroll",
    ].includes(window.location.href) ||
    window.top !== window ||
    window.frames.length !== 0 ||
    document.forms.length !== 0 ||
    document.scripts.length !== 0 ||
    document.readyState !== "complete"
  ) {
    return null;
  }
  const token = document
    .getElementById("zeus-control-fixture-v1")
    ?.getAttribute("content");
  if (typeof token !== "string" || !/^[0-9a-f]{32}$/.test(token)) {
    return null;
  }
  if (command === "prepare") return token;
  if (
    token !== expectedToken ||
    !Number.isSafeInteger(sequence) ||
    sequence <= 0
  ) {
    return null;
  }

  // This non-enumerable record is renderer-local recovery data, not an
  // authority. There is no callable page API. A newer sequence supersedes a
  // prior operation, and an early rollback fences a queued late apply.
  const slot = "__zeusQaScrollRecoveryV1";
  if (!Object.hasOwn(window, slot)) {
    Object.defineProperty(window, slot, { value: null, writable: true });
  }
  const last = window[slot];
  const validPosition = (position) =>
    Number.isFinite(position) && position >= 0 && position <= 10000;
  if (command === "rollback") {
    if (last && last.sequence > sequence) return false;
    window[slot] = { sequence };
    if (
      last?.sequence !== sequence ||
      !validPosition(last.before) ||
      window.scrollY !== last.after
    ) {
      return false;
    }
    window.scrollTo({
      top: last.before,
      left: window.scrollX,
      behavior: "instant",
    });
    return window.scrollY === last.before;
  }
  if (
    command !== "apply" ||
    !Number.isSafeInteger(delta) ||
    delta === 0 ||
    Math.abs(delta) > 480 ||
    !Number.isSafeInteger(expiresAt) ||
    Date.now() >= expiresAt ||
    (last && last.sequence >= sequence)
  ) {
    return null;
  }
  const before = window.scrollY;
  const next = Math.max(0, before + delta);
  if (!validPosition(before) || !validPosition(next)) return null;
  const recovery = { sequence, before, after: before };
  window[slot] = recovery;
  try {
    window.scrollTo({ top: next, left: window.scrollX, behavior: "instant" });
  } finally {
    recovery.after = window.scrollY;
  }
  const after = recovery.after;
  if (
    !validPosition(after) ||
    Math.abs(after - before) > Math.abs(delta) + 1 ||
    (after - before) * delta < 0
  ) {
    return null;
  }
  return [Math.round(before), Math.round(after)];
};
