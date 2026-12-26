const TIMING = { duration: 200, easing: "cubic-bezier(0.2, 0.8, 0.2, 1)" };
const STILL = "translate(0px, 0px)";

function canMove(element: Element): boolean {
  return typeof element.animate === "function" && !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export type Move = readonly [element: Element, x: number, y: number];
const gliding = new WeakMap<Element, Animation>();

export function glide(moves: readonly Move[]): void {
  if (moves.length === 0 || !canMove(moves[0][0])) return;
  const starts = moves.map(([element, x, y]) => {
    const { m41, m42 } = new DOMMatrix(getComputedStyle(element).transform);
    return `translate(${m41 + x}px, ${m42 + y}px)`;
  });
  moves.forEach(([element], index) => {
    gliding.get(element)?.cancel();
    gliding.set(element, element.animate([{ transform: starts[index] }, { transform: STILL }], TIMING));
  });
}

export function settle(element: HTMLElement): void {
  const [x, y = 0] = element.style.translate.split(" ").map(Number.parseFloat);
  if (Number.isNaN(x) || !canMove(element)) return;
  glide([[element, x, y]]);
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
