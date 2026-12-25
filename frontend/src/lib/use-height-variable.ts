import { useCallback } from "react";

export function useHeightVariable(name: `--${string}`) {
  return useCallback(
    (element: HTMLElement | null) => {
      if (!element) return;
      const root = document.documentElement;
      const observer = new ResizeObserver(() => {
        if (element.offsetHeight > 0) root.style.setProperty(name, `${element.offsetHeight}px`);
      });
      observer.observe(element);
      return () => {
        observer.disconnect();
        root.style.removeProperty(name);
      };
    },
    [name],
  );
}
