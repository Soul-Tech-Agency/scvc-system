const ACTS_ON_PRESS =
  "[data-slot$=-overlay], button, a[href], summary, [role=button], [role=checkbox], [role=radio], [role=switch], input:is([type=checkbox], [type=radio], [type=button], [type=submit], [type=reset], [type=file])";

function actsOnPress(target: Element): boolean {
  const pressed = target.closest("label")?.control ?? target;
  return pressed.closest(ACTS_ON_PRESS)?.matches(":not(:disabled)") ?? false;
}

function spendPress(page: Document, onClick: () => void) {
  const stop = () => {
    page.removeEventListener("mousedown", spend, true);
    page.removeEventListener("click", spendClick, true);
    page.removeEventListener("pointercancel", stop, true);
    page.removeEventListener("pointerdown", stop, true);
  };
  const spend = (event: Event) => {
    event.preventDefault();
    event.stopImmediatePropagation();
  };
  const spendClick = (event: MouseEvent) => {
    if (event.detail === 0) return;
    spend(event);
    stop();
    onClick();
  };
  page.addEventListener("mousedown", spend, true);
  page.addEventListener("click", spendClick, true);
  page.addEventListener("pointercancel", stop, true);
  page.addEventListener("pointerdown", stop, true);
}

export function spendPressesOutside(page: Document, isInside: (target: Element) => boolean, onClick: () => void) {
  const handlePointerDown = (event: PointerEvent) => {
    const target = event.target;
    if (!(target instanceof Element) || isInside(target) || !actsOnPress(target)) return;
    event.stopPropagation();
    spendPress(page, onClick);
  };
  page.addEventListener("pointerdown", handlePointerDown, true);
  return () => page.removeEventListener("pointerdown", handlePointerDown, true);
}
