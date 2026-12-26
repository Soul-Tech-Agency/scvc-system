const TIMING = { duration: 200, easing: "cubic-bezier(0.2, 0.8, 0.2, 1)" };
const STILL = "translate(0px, 0px)";

function canMove(element: Element): boolean {
  return typeof element.animate === "function" && !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function glide(element: Element, x: string, y: string): void {
  if (canMove(element)) element.animate([{ transform: `translate(${x}, ${y})` }, { transform: STILL }], { ...TIMING, composite: "add" });
}

export function settle(element: HTMLElement): void {
  const [x, y = "0px"] = element.style.translate.split(" ");
  if (!x || !canMove(element)) return;
  glide(element, x, y);
  element.animate([{ zIndex: 10 }, { zIndex: 10 }], TIMING);
}

export function fadeAway(element: HTMLElement, onto?: HTMLElement): void {
  if (!canMove(element)) return;
  const ghost = element.cloneNode() as HTMLElement;
  ghost.removeAttribute("data-card-id");
  ghost.removeAttribute("data-landing");
  const sizeOf = ({ offsetWidth, offsetHeight }: HTMLElement) => ({ width: `${offsetWidth}px`, height: `${offsetHeight}px` });
  const from = onto ? sizeOf(element) : {};
  const to = onto ? sizeOf(onto) : {};
  element.parentElement?.append(ghost);
  ghost.animate([{ ...from, opacity: 1 }, { ...to, opacity: 0 }], TIMING).onfinish = () => ghost.remove();
}

export function scrollToCard(section: Element | null | undefined): void {
  const running = (section?.getAnimations?.() ?? []).map((animation) => [animation, animation.currentTime] as const);
  for (const [animation] of running) animation.currentTime = TIMING.duration;
  section?.scrollIntoView({ block: "nearest" });
  for (const [animation, time] of running) animation.currentTime = time;
}
