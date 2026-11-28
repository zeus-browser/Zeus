if (document.hasFocus()) {
  (document.activeElement ?? document).dispatchEvent(
    new KeyboardEvent("keydown", {
      key: "F11",
      code: "F11",
      bubbles: true,
      cancelable: true,
      composed: true,
    }),
  );
}
