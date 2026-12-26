"use client";

import { Menu, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { useCallback, useRef } from "react";

import { useFocusBackWhenMenuCloses } from "@/components/shared/use-focus-back";
import { useShellNavigation } from "@/components/shared/use-shell-navigation";
import { useSidebar } from "@/components/ui/sidebar";
import { bottomBarItems } from "@/lib/bottom-bar";
import type { CompanyKind } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";
import { cn } from "@/lib/utils";

const BAR_TEXTS = {
  name: "Atalhos",
  more: "Mais",
  holdsCurrentPage: ", contém a página atual",
  toReview: (count: number) => `, ${count} para revisar`,
};

const HEIGHT_VARIABLE = "--bottom-bar-height";
const DESTINATIONS_WHEN_NARROW = 2;

const PLACE_CLASSES =
  "relative flex size-full min-h-14 flex-col items-center justify-center gap-0.5 py-1 text-center text-xs outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset";
const ACTIVE_CLASSES =
  "font-semibold before:absolute before:inset-x-0 before:top-0 before:h-1 before:bg-sidebar-primary forced-colors:before:bg-[Highlight]";

function Place({ icon: Icon, label, isActive, hasDot }: {
  icon: LucideIcon;
  label: string;
  isActive: boolean;
  hasDot?: boolean;
}) {
  return (
    <>
      <span className={cn("relative rounded-full px-3 py-0.5 transition-colors", isActive && "bg-accent")}>
        <Icon aria-hidden="true" className="size-5" />
        {hasDot ? (
          <span
            aria-hidden="true"
            data-testid="bottom-bar-review-dot"
            className="absolute top-0 right-2 size-2 rounded-full bg-sidebar-primary forced-colors:bg-[Highlight]"
          />
        ) : null}
      </span>
      <span className="max-w-full wrap-break-word">{label}</span>
    </>
  );
}

function useLastVisibleHeight() {
  return useCallback((bar: HTMLElement | null) => {
    if (!bar) return;
    const root = document.documentElement;
    const observer = new ResizeObserver(() => {
      if (bar.offsetHeight > 0) root.style.setProperty(HEIGHT_VARIABLE, `${bar.offsetHeight}px`);
    });
    observer.observe(bar);
    return () => {
      observer.disconnect();
      root.style.removeProperty(HEIGHT_VARIABLE);
    };
  }, []);
}

export function BottomBar({ kind, membership }: { kind: CompanyKind; membership: Membership }) {
  const { isMobile } = useSidebar();
  return isMobile ? <PhoneBar kind={kind} membership={membership} /> : null;
}

function PhoneBar({ kind, membership }: { kind: CompanyKind; membership: Membership }) {
  const { openMobile, setOpenMobile } = useSidebar();
  const { options, activeHref, reviewCount, isSettled } = useShellNavigation(kind, membership);
  const { destinations, hasMore } = bottomBarItems(kind, membership, options);
  const more = useRef<HTMLButtonElement>(null);
  const openedHere = useRef(false);
  const reserveHeight = useLastVisibleHeight();
  useFocusBackWhenMenuCloses(() => {
    if (openedHere.current) more.current?.focus();
    openedHere.current = false;
  });
  const isMoreActive = activeHref !== null && !destinations.some(({ item }) => item.href === activeHref);

  return (
    <nav
      ref={reserveHeight}
      aria-label={BAR_TEXTS.name}
      data-slot="bottom-bar"
      className="@container/bar fixed inset-x-0 bottom-0 z-20 border-t bg-background pr-[env(safe-area-inset-right)] pb-[env(safe-area-inset-bottom)] pl-[env(safe-area-inset-left)] md:hidden print:hidden [@media(max-height:479.98px)]:hidden"
    >
      <ul className="flex min-h-14">
        {(isSettled ? destinations : []).map(({ item, label }, index) => {
          const isActive = item.href === activeHref;
          return (
            <li
              key={item.href}
              className={cn(
                "flex-1",
                hasMore && index >= DESTINATIONS_WHEN_NARROW && "@max-[19rem]/bar:hidden",
              )}
            >
              <Link
                href={item.href}
                aria-label={label === item.label ? undefined : item.label}
                aria-current={isActive ? "page" : undefined}
                className={cn(PLACE_CLASSES, isActive && ACTIVE_CLASSES)}
              >
                <Place icon={item.icon} label={label} isActive={isActive} />
              </Link>
            </li>
          );
        })}
        {isSettled && hasMore ? (
          <li className="flex-1">
            <button
              ref={more}
              type="button"
              aria-haspopup="dialog"
              aria-expanded={openMobile}
              onClick={() => {
                openedHere.current = true;
                setOpenMobile(true);
              }}
              className={cn(PLACE_CLASSES, isMoreActive && ACTIVE_CLASSES)}
            >
              <Place icon={Menu} label={BAR_TEXTS.more} isActive={isMoreActive} hasDot={reviewCount > 0} />
              {isMoreActive ? <span className="sr-only">{BAR_TEXTS.holdsCurrentPage}</span> : null}
              {reviewCount > 0 ? <span className="sr-only">{BAR_TEXTS.toReview(reviewCount)}</span> : null}
            </button>
          </li>
        ) : null}
      </ul>
    </nav>
  );
}
