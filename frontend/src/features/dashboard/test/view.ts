import { act } from "@testing-library/react";

import { cardTitleId } from "../lib/focus-card";

type Watch = { callback: IntersectionObserverCallback; targets: Set<Element> };

export function fakeView() {
  const watches = new Set<Watch>();
  const hidden = new Set<string>();
  const isSeen = (target: Element) => ![...hidden].some((id) => target.contains(document.getElementById(cardTitleId(id))));
  const tell = ({ callback, targets }: Watch) =>
    callback(
      [...targets].map((target) => ({ target, isIntersecting: isSeen(target) }) as unknown as IntersectionObserverEntry),
      {} as IntersectionObserver,
    );

  class FakeIntersectionObserver {
    private readonly watch: Watch;
    constructor(callback: IntersectionObserverCallback) {
      this.watch = { callback, targets: new Set() };
      watches.add(this.watch);
      queueMicrotask(() => act(() => void (watches.has(this.watch) && tell(this.watch))));
    }
    observe(target: Element) {
      this.watch.targets.add(target);
    }
    unobserve(target: Element) {
      this.watch.targets.delete(target);
    }
    disconnect() {
      watches.delete(this.watch);
    }
  }
  globalThis.IntersectionObserver = FakeIntersectionObserver as unknown as typeof IntersectionObserver;

  const move = (change: () => void) =>
    act(() => {
      change();
      watches.forEach(tell);
    });
  return {
    hide: (...ids: string[]) => move(() => ids.forEach((id) => hidden.add(id))),
    show: (...ids: string[]) => move(() => ids.forEach((id) => hidden.delete(id))),
  };
}
