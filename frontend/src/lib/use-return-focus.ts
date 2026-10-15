import { useCallback, useEffect, useRef } from "react";

const STABLE_CONTAINER = "table, ul, ol, [role='table'], [role='list']";

let lastFocused: HTMLElement | null = null;
let tracking = false;

function trackFocus(): void {
  if (tracking) return;
  tracking = true;
  document.addEventListener(
    "focusin",
    (event) => {
      if (event.target instanceof HTMLElement && event.target !== document.body) {
        lastFocused = event.target;
      }
    },
    true,
  );
}

function currentFocus(): Element | null {
  const active = document.activeElement;
  return active && active !== document.body ? active : lastFocused;
}

function openerOf(active: Element | null): HTMLElement | null {
  if (!(active instanceof HTMLElement) || active === document.body) return null;
  const menu = active.closest("[role='menu']");
  const triggerId = menu?.getAttribute("aria-labelledby");
  const trigger = triggerId ? document.getElementById(triggerId) : null;
  return trigger ?? active;
}

function focusWithoutTabStop(element: HTMLElement): void {
  if (!element.hasAttribute("tabindex")) element.setAttribute("tabindex", "-1");
  element.focus();
}

export function useReturnFocus(onCloseAutoFocus?: (event: Event) => void) {
  const opener = useRef<HTMLElement | null>(null);
  const container = useRef<HTMLElement | null>(null);

  useEffect(trackFocus, []);

  const handleOpenAutoFocus = useCallback(() => {
    const target = openerOf(currentFocus());
    opener.current = target;
    container.current = target?.closest<HTMLElement>(STABLE_CONTAINER) ?? null;
  }, []);

  const handleCloseAutoFocus = useCallback(
    (event: Event) => {
      onCloseAutoFocus?.(event);
      if (event.defaultPrevented) return;
      const target = opener.current;
      const fallback = container.current;
      opener.current = null;
      container.current = null;
      if (target?.isConnected) {
        event.preventDefault();
        target.focus();
        return;
      }
      const stable =
        (fallback?.isConnected ? fallback : null) ??
        document.querySelector<HTMLElement>("main h1") ??
        document.querySelector<HTMLElement>("h1");
      if (stable) {
        event.preventDefault();
        focusWithoutTabStop(stable);
      }
    },
    [onCloseAutoFocus],
  );

  return { onOpenAutoFocus: handleOpenAutoFocus, onCloseAutoFocus: handleCloseAutoFocus };
}
