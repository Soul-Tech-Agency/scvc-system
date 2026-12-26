import { useRouter } from "next/navigation";
import { useEffect, useState } from "react";

import { watchBrowserBack } from "@/lib/browser-back";
import { askBeforeLeaving } from "@/lib/leaving";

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
  const [asked, setAsked] = useState<{ leave: () => void } | null>(null);
  useLeaveWarning(active);

  useEffect(() => {
    if (!active) return;
    const ask = (event: MouseEvent) => {
      const next = leavingAddress(event);
      if (!next) return;
      event.preventDefault();
      event.stopPropagation();
      setAsked({ leave: () => router.push(next) });
    };
    document.addEventListener("click", ask, true);
    const forget = askBeforeLeaving((leave) => setAsked({ leave }));
    const forgetBack = watchBrowserBack((event) => {
      event.preventDefault();
      const { key } = event.destination;
      setAsked({ leave: () => window.navigation.traverseTo(key) });
    });
    return () => {
      document.removeEventListener("click", ask, true);
      forgetBack();
      forget();
    };
  }, [active, router]);

  return {
    asking: asked !== null,
    stay: () => setAsked(null),
    leave: () => asked?.leave(),
  };
}
