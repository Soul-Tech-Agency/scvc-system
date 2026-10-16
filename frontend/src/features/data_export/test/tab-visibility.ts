function announceVisibilityChange(): void {
  document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
}

export function hideTab(): void {
  Object.defineProperty(document, "visibilityState", {
    configurable: true,
    get: () => "hidden",
  });
  announceVisibilityChange();
}

export function showTab(): void {
  Reflect.deleteProperty(document, "visibilityState");
  announceVisibilityChange();
}
