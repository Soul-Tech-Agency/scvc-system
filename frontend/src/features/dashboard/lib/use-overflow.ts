import { useLayoutEffect, useRef, useState } from "react";

function isCut(section: HTMLElement): boolean {
  const body = section.querySelector<HTMLElement>("[data-card-body]");
  if (!body) return false;
  const action = body.querySelector<HTMLElement>("[data-card-action]")?.offsetHeight ?? 0;
  const items = [...body.querySelectorAll<HTMLElement>("[data-card-item]")];
  const needed = items.reduce((total, item) => total + item.offsetHeight, 0);
  const clamped = [...section.querySelectorAll<HTMLElement>("[data-card-clamp]")];
  return (
    needed > body.clientHeight - action || clamped.some((text) => text.scrollHeight > text.clientHeight + 1)
  );
}

export function useOverflow(enabled: boolean) {
  const ref = useRef<HTMLElement>(null);
  const [overflows, setOverflows] = useState(false);
  useLayoutEffect(() => {
    const section = ref.current;
    if (!section || !enabled) return;
    const observer = new ResizeObserver(() => setOverflows(isCut(section)));
    section
      .querySelectorAll("[data-card-body], [data-card-item], [data-card-action], [data-card-clamp]")
      .forEach((element) => observer.observe(element));
    return () => observer.disconnect();
  });
  return { ref, overflows: enabled && overflows };
}
