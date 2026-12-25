import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";

import { useLeaveWarning } from "./use-leave-warning";

function leavingAddress(event: MouseEvent): string | null {
  if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return null;
  const link = event.target instanceof Element ? event.target.closest("a") : null;
  if (!link?.href || (link.target && link.target !== "_self") || link.hasAttribute("download")) return null;
  const { origin, pathname, search, hash } = new URL(link.href);
  if (origin !== location.origin || (pathname === location.pathname && search === location.search)) return null;
  return `${pathname}${search}${hash}`;
}

export function useLeaveGuard(active: boolean) {
  const router = useRouter();
  const [address, setAddress] = useState<string | null>(null);
  useLeaveWarning(active);

  useEffect(() => {
    if (!active) return;
    const ask = (event: MouseEvent) => {
      const next = leavingAddress(event);
      if (!next) return;
      event.preventDefault();
      event.stopPropagation();
      setAddress(next);
    };
    document.addEventListener("click", ask, true);
    return () => document.removeEventListener("click", ask, true);
  }, [active]);

  return {
    asking: address !== null,
    stay: () => setAddress(null),
    leave: () => {
      if (address) router.push(address);
    },
  };
}
