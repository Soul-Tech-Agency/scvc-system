import { useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";

const USUAL_REM = 16;

function remInPixels(): number {
  return Number.parseFloat(getComputedStyle(document.documentElement).fontSize) || USUAL_REM;
}

function isNarrow(number: HTMLElement): boolean {
  return number.clientWidth > 0 && number.clientWidth < Number(number.dataset.cardNeeds);
}

const measures = new Map<Element, () => void>();
let shared: ResizeObserver | null = null;

function onResize(element: Element, measure: () => void): () => void {
  shared ??= new ResizeObserver((entries) =>
    flushSync(() => entries.forEach(({ target }) => measures.get(target)?.())),
  );
  const observer = shared;
  measures.set(element, measure);
  observer.observe(element);
  return () => {
    measures.delete(element);
    observer.unobserve(element);
  };
}

export function useWidth<T extends HTMLElement>() {
  const ref = useRef<T>(null);
  const [width, setWidth] = useState<number | null>(null);
  const [rem, setRem] = useState(USUAL_REM);
  useLayoutEffect(() => {
    const element = ref.current;
    if (!element) return;
    const measure = () => {
      setWidth(element.clientWidth || null);
      setRem(remInPixels());
    };
    measure();
    return onResize(element, measure);
  }, []);
  return { ref, width, rem };
}

function isCut(section: HTMLElement): boolean {
  const body = section.querySelector<HTMLElement>("[data-card-body]");
  if (!body) return false;
  const action = body.querySelector<HTMLElement>("[data-card-action]")?.offsetHeight ?? 0;
  const items = [...body.querySelectorAll<HTMLElement>("[data-card-item]")];
  const rem = remInPixels();
  const needed = items.reduce(
    (total, { dataset, offsetHeight }) => total + (dataset.cardHeight ? Number(dataset.cardHeight) * rem : offsetHeight),
    0,
  );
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
    const body = section.querySelector("[data-card-body]");
    if (body) changes.observe(body, { subtree: true, childList: true, attributes: true, attributeFilter: ["style"] });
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
