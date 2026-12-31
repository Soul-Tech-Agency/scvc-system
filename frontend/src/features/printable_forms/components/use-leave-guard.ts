"use client";

import { useRouter } from "next/navigation";
import { useEffect, useRef, useState } from "react";

export type LeaveDecision = "ask" | "flush" | "leave";

function internalHref(event: MouseEvent): string | null {
  if (event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return null;
  const target = event.target instanceof Element ? event.target.closest("a[href]") : null;
  if (!(target instanceof HTMLAnchorElement)) return null;
  if (target.target && target.target !== "_self") return null;
  if (target.hasAttribute("download")) return null;
  const url = new URL(target.href, window.location.href);
  if (url.origin !== window.location.origin) return null;
  if (url.pathname === window.location.pathname && url.search === window.location.search) return null;
  return `${url.pathname}${url.search}${url.hash}`;
}

export function useLeaveGuard(decide: () => LeaveDecision, flush?: () => Promise<boolean>) {
  const router = useRouter();
  const [pendingHref, setPendingHref] = useState<string | null>(null);
  const latest = useRef({ decide, flush });

  useEffect(() => {
    latest.current = { decide, flush };
  });

  useEffect(() => {
    const onClick = (event: MouseEvent) => {
      const href = internalHref(event);
      if (!href) return;
      const decision = latest.current.decide();
      if (decision === "leave") return;
      event.preventDefault();
      event.stopPropagation();
      if (decision === "ask") {
        setPendingHref(href);
        return;
      }
      void (latest.current.flush?.() ?? Promise.resolve(true)).then((saved) => {
        if (saved) router.push(href);
        else setPendingHref(href);
      });
    };
    document.addEventListener("click", onClick, true);
    return () => document.removeEventListener("click", onClick, true);
  }, [router]);

  return {
    open: pendingHref !== null,
    cancel: () => setPendingHref(null),
    leave: () => {
      const href = pendingHref;
      setPendingHref(null);
      if (href) router.push(href);
    },
  };
}
