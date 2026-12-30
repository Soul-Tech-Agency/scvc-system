"use client";

import { Menu, type LucideIcon } from "lucide-react";
import Link from "next/link";
import { useRef } from "react";

import { useFocusBackWhenMenuCloses } from "@/components/shared/use-focus-back";
import { useShellNavigation } from "@/components/shared/use-shell-navigation";
import { useSidebar } from "@/components/ui/sidebar";
import { bottomBarItems } from "@/lib/bottom-bar";
import { MY_TASKS_HREF, type CompanyKind } from "@/lib/navigation";
import type { Membership } from "@/lib/permissions";
import { scaleReviewCountLabel } from "@/lib/records/scale-review-summary";
import { needYouText } from "@/lib/records/task-notice";
import { useHeightVariable } from "@/lib/use-height-variable";
import { cn } from "@/lib/utils";

const BAR_TEXTS = {
  name: "Atalhos",
  more: "Mais",
  holdsCurrentPage: ", contém a página atual",
  toReview: (count: number) => `, ${count} para revisar`,
  needYou: (count: number) => `, ${needYouText(count)}`,
  needYouInMyTasks: (count: number) => `, ${needYouText(count)} em Minhas tarefas`,
};

const DESTINATIONS_WHEN_NARROW = 2;

const PLACE_CLASSES =
  "relative flex size-full min-h-14 flex-col items-center justify-center gap-0.5 py-1 text-center text-xs outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset";
const ACTIVE_CLASSES =
  "font-semibold before:absolute before:inset-x-0 before:top-0 before:h-1 before:bg-sidebar-primary forced-colors:before:bg-[Highlight]";

function Place({ icon: Icon, label, isActive, hasDot, count = 0 }: {
  icon: LucideIcon;
  label: string;
  isActive: boolean;
  hasDot?: boolean;
  count?: number;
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
        {count > 0 ? (
          <span
            aria-hidden="true"
            className="absolute -top-1 left-1/2 ml-1 min-w-4 rounded-full bg-sidebar-primary px-1 text-xs leading-4 font-semibold text-sidebar-primary-foreground tabular-nums forced-colors:border"
          >
            {scaleReviewCountLabel(count)}
          </span>
        ) : null}
      </span>
      <span className="max-w-full wrap-break-word">{label}</span>
    </>
  );
}

export function BottomBar({ kind, membership }: { kind: CompanyKind; membership: Membership }) {
  const { isMobile } = useSidebar();
  return isMobile ? <PhoneBar kind={kind} membership={membership} /> : null;
}

function PhoneBar({ kind, membership }: { kind: CompanyKind; membership: Membership }) {
  const { openMobile, setOpenMobile } = useSidebar();
  const { options, activeHref, reviewCount, taskCount, isSettled } = useShellNavigation(kind, membership);
  const { destinations, hasMore } = bottomBarItems(kind, membership, options);
  const taskCountOnMore = destinations.some(({ item }) => item.href === MY_TASKS_HREF) ? 0 : taskCount;
  const more = useRef<HTMLButtonElement>(null);
  const openedHere = useRef(false);
  const reserveHeight = useHeightVariable("--bottom-bar-height");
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
          const count = item.href === MY_TASKS_HREF ? taskCount : 0;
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
                <Place icon={item.icon} label={label} isActive={isActive} count={count} />
                {count > 0 ? <span className="sr-only">{BAR_TEXTS.needYou(count)}</span> : null}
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
              <Place icon={Menu} label={BAR_TEXTS.more} isActive={isMoreActive} hasDot={reviewCount > 0 || taskCountOnMore > 0} />
              {isMoreActive ? <span className="sr-only">{BAR_TEXTS.holdsCurrentPage}</span> : null}
              {reviewCount > 0 ? <span className="sr-only">{BAR_TEXTS.toReview(reviewCount)}</span> : null}
              {taskCountOnMore > 0 ? <span className="sr-only">{BAR_TEXTS.needYouInMyTasks(taskCountOnMore)}</span> : null}
            </button>
          </li>
        ) : null}
      </ul>
    </nav>
  );
}
