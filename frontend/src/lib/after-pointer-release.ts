let pressed = false;
let listening = false;
let isFocusMoving = false;
const waiting: (() => void)[] = [];
const arriving: (() => void)[] = [];

function arrive(): void {
  isFocusMoving = false;
  for (const callback of arriving.splice(0)) callback();
}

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
  window.addEventListener(
    "focusout",
    (event) => {
      isFocusMoving = event.relatedTarget !== null;
      if (isFocusMoving) window.setTimeout(arrive, 0);
    },
    true,
  );
  window.addEventListener("focusin", arrive, true);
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
  else if (isFocusMoving) arriving.push(callback);
  else callback();
}
