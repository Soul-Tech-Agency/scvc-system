function matchesWidth(query: string, width: number): boolean {
  const conditions = [...query.matchAll(/\((min|max)-width:\s*(\d+)(px|rem)\)/g)];
  if (conditions.length === 0) return false;
  return conditions.every(([, bound, value, unit]) => {
    const limit = Number(value) * (unit === "rem" ? 16 : 1);
    return bound === "min" ? width >= limit : width <= limit;
  });
}

let coarsePointer = false;

export function setCoarsePointer(value: boolean): void {
  coarsePointer = value;
}

function matchesQuery(query: string): boolean {
  if (/\(pointer:\s*coarse\)/.test(query)) return coarsePointer;
  return matchesWidth(query, window.innerWidth);
}

export function installMatchMedia(): void {
  Object.defineProperty(window, "matchMedia", {
    configurable: true,
    writable: true,
    value: (query: string): MediaQueryList => ({
      matches: matchesQuery(query),
      media: query,
      onchange: null,
      addEventListener: (_type: string, listener: EventListenerOrEventListenerObject) => window.addEventListener("resize", listener),
      removeEventListener: (_type: string, listener: EventListenerOrEventListenerObject) => window.removeEventListener("resize", listener),
      addListener: () => undefined,
      removeListener: () => undefined,
      dispatchEvent: () => false,
    }),
  });
}

export function setViewportWidth(width: number): void {
  Object.defineProperty(window, "innerWidth", {
    configurable: true,
    writable: true,
    value: width,
  });
}
