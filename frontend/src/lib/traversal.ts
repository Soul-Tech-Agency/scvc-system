let traversedTo: string | null = null;

function addressOf(pathname: string, search: string): string {
  return `${pathname}?${new URLSearchParams(search).toString()}`;
}

if (typeof window !== "undefined") {
  const [entry] = window.performance?.getEntriesByType?.("navigation") ?? [];
  if (entry && "type" in entry && entry.type === "back_forward") {
    traversedTo = addressOf(window.location.pathname, window.location.search);
  }
  window.addEventListener("popstate", () => {
    traversedTo = addressOf(window.location.pathname, window.location.search);
  });
}

export function isTraversal(pathname: string, search: string): boolean {
  return traversedTo === addressOf(pathname, search);
}

export function clearTraversal(): void {
  traversedTo = null;
}
