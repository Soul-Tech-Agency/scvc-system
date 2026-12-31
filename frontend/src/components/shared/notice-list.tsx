"use client";

import { ChevronRight } from "lucide-react";
import Link from "next/link";
import { useState } from "react";

import { NOTICE_CATEGORIES, type NoticeCategory } from "@/components/shared/notice-categories";
import type { AppNotice } from "@/components/shared/notice-source";
import { Button } from "@/components/ui/button";
import { formatCount } from "@/lib/formatters";
import { cn } from "@/lib/utils";

const DISMISS_LABEL = "Estou ciente";
const URGENT = { word: "Urgente", card: "bg-destructive-soft", accent: "text-destructive" } as const;
const CATEGORY_ORDER = Object.keys(NOTICE_CATEGORIES) as NoticeCategory[];

function spoken({ category, isUrgent }: AppNotice): string {
  return [isUrgent ? URGENT.word : null, NOTICE_CATEGORIES[category].name].filter(Boolean).join(", ");
}

export function noticeLinkId(noticeId: string): string {
  return `aviso-${noticeId}`;
}

function NoticeCard({
  notice,
  onFollow,
  onDismissed,
}: {
  notice: AppNotice;
  onFollow: () => void;
  onDismissed: () => void;
}) {
  const [isHiding, setIsHiding] = useState(false);
  const hide = async () => {
    if (isHiding || !notice.dismiss) return;
    setIsHiding(true);
    const isDone = await notice.dismiss();
    setIsHiding(false);
    if (isDone) onDismissed();
  };
  const category = NOTICE_CATEGORIES[notice.category];
  const { card, accent } = notice.isUrgent ? URGENT : category;
  const pill = notice.isUrgent ? URGENT.word : notice.count === undefined ? null : formatCount(notice.count);
  const Icon = category.icon;
  return (
    <li
      className={cn(
        "group/notice relative flex items-center gap-3 rounded-xl border border-transparent py-3 pr-3 pl-3.5 @max-[16rem]:flex-wrap",
        card,
      )}
    >
      <Icon aria-hidden="true" className={cn("size-5 shrink-0", accent)} />
      <div className="min-w-0 flex-1 @max-[16rem]:order-last @max-[16rem]:basis-full">
        <Link
          id={noticeLinkId(notice.id)}
          href={notice.href}
          onClick={onFollow}
          className="block outline-none after:absolute after:inset-0 after:rounded-xl focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset"
        >
          <span className="sr-only">{`${spoken(notice)}: `}</span>
          <span className="block font-semibold max-sm:text-base">{notice.title}</span>
          <span className="sr-only">{notice.count === undefined ? ". " : `, ${formatCount(notice.count)}. `}</span>
          <span
            className={cn(
              "block",
              notice.isSoon ? "font-semibold" : "text-muted-foreground",
              notice.isLong && "line-clamp-3 wrap-anywhere",
            )}
          >
            {notice.detail}
          </span>
        </Link>
        {notice.shortcut ? (
          <Link
            href={notice.shortcut.href}
            onClick={onFollow}
            className={cn(
              "relative z-10 inline-flex min-h-6 items-center rounded-sm font-medium underline underline-offset-3 outline-none focus-visible:ring-2 focus-visible:ring-ring max-md:min-h-11",
              accent,
            )}
          >
            {notice.shortcut.label}
          </Link>
        ) : null}
        {notice.dismiss ? (
          <button
            type="button"
            aria-label={`${DISMISS_LABEL}: ${notice.title}`}
            aria-disabled={isHiding}
            onClick={() => void hide()}
            className={cn(
              "relative z-10 inline-flex min-h-6 items-center rounded-sm font-medium underline underline-offset-3 outline-none focus-visible:ring-2 focus-visible:ring-ring aria-disabled:opacity-50 max-md:min-h-11",
              accent,
            )}
          >
            {DISMISS_LABEL}
          </button>
        ) : null}
      </div>
      {pill ? (
        <span
          aria-hidden="true"
          className={cn("rounded-full bg-popover px-2.5 py-0.5 font-semibold tabular-nums", accent)}
        >
          {pill}
        </span>
      ) : null}
      <ChevronRight
        aria-hidden="true"
        className="size-4.5 shrink-0 text-muted-foreground group-hover/notice:text-foreground @max-[16rem]:hidden"
      />
    </li>
  );
}

export function NoticeList({
  notices,
  onFollow,
  onEmptied,
}: {
  notices: AppNotice[];
  onFollow: () => void;
  onEmptied?: () => void;
}) {
  const [chosen, setChosen] = useState<NoticeCategory | null>(null);
  const present = CATEGORY_ORDER.filter((category) => notices.some((notice) => notice.category === category));
  const current = chosen && present.length > 1 && present.includes(chosen) ? chosen : null;
  const ordered = [
    ...notices.filter((notice) => notice.isUrgent),
    ...notices.filter((notice) => notice.isSoon && !notice.isUrgent),
    ...present.flatMap((category) =>
      notices.filter((notice) => !notice.isUrgent && !notice.isSoon && notice.category === category),
    ),
  ];
  const shown = ordered.filter((notice) => current === null || notice.category === current);
  const focusAfter = (index: number) => {
    const next = shown[index + 1] ?? shown[index - 1] ?? ordered.find(({ id }) => id !== shown[index].id);
    const link = next ? document.getElementById(noticeLinkId(next.id)) : null;
    if (link) link.focus();
    else onEmptied?.();
  };
  const options = [
    { value: null, label: "Todos", count: notices.length },
    ...present.map((category) => ({
      value: category,
      label: NOTICE_CATEGORIES[category].short,
      count: notices.filter((notice) => notice.category === category).length,
    })),
  ];

  return (
    <div className="flex flex-col gap-3">
      {present.length > 1 ? (
        <div role="group" aria-label="Filtrar por categoria" className="flex flex-wrap gap-1.5">
          {options.map(({ value, label, count }) => (
            <Button
              key={label}
              type="button"
              size="sm"
              variant={value === current ? "default" : "secondary"}
              aria-pressed={value === current}
              onClick={() => setChosen(value)}
              className="rounded-full px-3 max-md:h-11 max-md:px-2.5"
            >
              {`${label} ${count}`}
            </Button>
          ))}
        </div>
      ) : null}
      <ul className="@container flex flex-col gap-2">
        {shown.map((notice, index) => (
          <NoticeCard key={notice.id} notice={notice} onFollow={onFollow} onDismissed={() => focusAfter(index)} />
        ))}
      </ul>
    </div>
  );
}
