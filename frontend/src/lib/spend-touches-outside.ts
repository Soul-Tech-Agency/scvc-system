function spendTouch(page: Document) {
  const stop = () => {
    page.removeEventListener("touchend", spendTouchEnd, true);
    page.removeEventListener("touchcancel", stop, true);
    page.removeEventListener("click", spendClick, true);
    page.removeEventListener("pointerdown", stopAtNextTouch, true);
  };
  const spendTouchEnd = (event: TouchEvent) => {
    if (event.cancelable) event.preventDefault();
    if (event.touches.length === 0) stop();
  };
  const spendClick = (event: MouseEvent) => {
    if (event.detail === 0) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    stop();
  };
  const stopAtNextTouch = (event: PointerEvent) => {
    if (event.isPrimary) stop();
  };
  page.addEventListener("touchend", spendTouchEnd, { capture: true, passive: false });
  page.addEventListener("touchcancel", stop, true);
  page.addEventListener("click", spendClick, true);
  page.addEventListener("pointerdown", stopAtNextTouch, true);
}

export function spendTouchesOutside(content: HTMLElement | null) {
  if (!content) return;
  const page = content.ownerDocument;
  const handlePointerDown = (event: PointerEvent) => {
    if (event.pointerType === "mouse" || event.composedPath().includes(content)) return;
    spendTouch(page);
  };
  page.addEventListener("pointerdown", handlePointerDown, true);
  return () => page.removeEventListener("pointerdown", handlePointerDown, true);
}
