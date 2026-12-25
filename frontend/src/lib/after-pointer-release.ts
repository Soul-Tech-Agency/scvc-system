let pressed = false;
let listening = false;
const waiting: (() => void)[] = [];

function release(): void {
  pressed = false;
  if (waiting.length === 0) return;
  const callbacks = waiting.splice(0);
  window.setTimeout(() => {
    for (const callback of callbacks) callback();
  }, 0);
}

function listen(): void {
  if (listening || typeof window === "undefined") return;
  listening = true;
  window.addEventListener(
    "pointerdown",
    () => {
      pressed = true;
    },
    true,
  );
  window.addEventListener("pointerup", release, true);
  window.addEventListener("pointercancel", release, true);
}

export function isPointerPressed(): boolean {
  return pressed;
}

export function watchPointer(): void {
  listen();
}

export function afterPointerRelease(callback: () => void): void {
  listen();
  if (pressed) waiting.push(callback);
  else callback();
}
