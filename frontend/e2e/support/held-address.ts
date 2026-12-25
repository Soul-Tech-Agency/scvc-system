import type { Page } from "@playwright/test";

type HeldWindow = Window & { holdTimers: () => void; releaseTimers: () => void };

export async function prepareHeldAddress(page: Page): Promise<void> {
  await page.addInitScript(() => {
    const setTimer = window.setTimeout.bind(window);
    const clearTimer = window.clearTimeout.bind(window);
    const now = performance.now.bind(performance);
    const held = new Map<number, () => void>();
    let holding = false;
    let nextId = -1;
    const patchedSet = (callback: TimerHandler, delay?: number, ...args: unknown[]) => {
      if (!holding || !delay || typeof callback !== "function") return setTimer(callback, delay, ...args);
      const id = nextId;
      nextId -= 1;
      held.set(id, () => callback(...args));
      return id;
    };
    window.setTimeout = patchedSet as typeof window.setTimeout;
    window.clearTimeout = ((id?: number) => {
      if (id !== undefined && held.delete(id)) return;
      clearTimer(id);
    }) as typeof window.clearTimeout;
    Object.assign(window, {
      holdTimers: () => {
        const stopped = now() + 1_000;
        performance.now = () => stopped;
        holding = true;
      },
      releaseTimers: () => {
        holding = false;
        performance.now = now;
        const callbacks = [...held.values()];
        held.clear();
        callbacks.forEach((callback) => callback());
      },
    });
  });
}

export async function holdAddress(page: Page): Promise<void> {
  await page.evaluate(() => (window as unknown as HeldWindow).holdTimers());
}

export async function releaseAddress(page: Page): Promise<void> {
  await page.evaluate(
    () =>
      new Promise<void>((resolve) => {
        (window as unknown as HeldWindow).releaseTimers();
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
      }),
  );
}
