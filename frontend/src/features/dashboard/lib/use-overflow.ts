import { useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";

function isNarrow(number: HTMLElement): boolean {
  return number.clientWidth > 0 && number.clientWidth < Number(number.dataset.cardNeeds);
}

export function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState<number | null>(null);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const measure = () => setWidth(element.clientWidth || null);
    measure();
    const observer = new ResizeObserver(() => flushSync(measure));
    observer.observe(element);
    return () => observer.disconnect();
  }, []);
  return { ref, width };
}

function isCut(section: HTMLElement): boolean {
  const body = section.querySelector<HTMLElement>("[data-card-body]");
  if (!body) return false;
  const action = body.querySelector<HTMLElement>("[data-card-action]")?.offsetHeight ?? 0;
  const items = [...body.querySelectorAll<HTMLElement>("[data-card-item]")];
  const needed = items.reduce((total, item) => total + Number(item.dataset.cardHeight ?? item.offsetHeight), 0);
  const clamped = [...section.querySelectorAll<HTMLElement>("[data-card-clamp]")];
  return (
    needed > body.clientHeight - action ||
    items.some((item) => item.scrollWidth > item.clientWidth + 1) ||
    clamped.some((text) => text.scrollHeight > text.clientHeight + 1) ||
    [...body.querySelectorAll<HTMLElement>("[data-card-needs]")].some(isNarrow)
  );
}

export function useOverflow(enabled: boolean) {
  const ref = useRef<HTMLElement>(null);
  const [overflows, setOverflows] = useState(false);
  useLayoutEffect(() => {
    const section = ref.current;
    if (!section || !enabled) return;
    const measure = () => setOverflows(isCut(section));
    const observer = new ResizeObserver(measure);
    const changes = new MutationObserver(measure);
    changes.observe(section, { subtree: true, childList: true, attributes: true, attributeFilter: ["style"] });
    section
      .querySelectorAll("[data-card-body], [data-card-item], [data-card-action], [data-card-clamp]")
      .forEach((element) => observer.observe(element));
    return () => {
      observer.disconnect();
      changes.disconnect();
    };
  });
  return { ref, overflows: enabled && overflows };
}
