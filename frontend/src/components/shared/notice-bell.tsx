"use client";

import { Bell } from "lucide-react";
import { useId, useRef, useState } from "react";

import { useCertificateNotices } from "@/components/shared/certificate-expiry-notice";
import { NoticeList, noticeLinkId } from "@/components/shared/notice-list";
import { PURGE_SIGNAL, useNoticeSound } from "@/components/shared/use-notice-sound";
import { useNoticeToast } from "@/components/shared/use-notice-toast";
import { useWeighingNotices } from "@/components/shared/weighing-notices";
import { usePurchaseNotices } from "@/components/shared/purchase-notices";
import { useReopenNotices } from "@/components/shared/reopen-notices";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { Sheet, SheetContent, SheetHeader, SheetTitle, SheetTrigger } from "@/components/ui/sheet";
import { Spinner } from "@/components/ui/spinner";
import { Switch } from "@/components/ui/switch";
import { useActiveCompany } from "@/lib/account/active-company-context";
import type { CompanyKind } from "@/lib/navigation";
import { setNoticeSoundOn, useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { allowNoticeTones } from "@/lib/notice-tones";
import type { Membership } from "@/lib/permissions";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

export const NOTICES_TEXTS = {
  title: "Avisos",
  sound: "Som dos avisos",
  soundScope: "Vale só neste aparelho.",
  empty: "Nenhum aviso.",
  loading: "Carregando…",
  error: "Não foi possível carregar. Tentar de novo.",
} as const;

export function noticesLabel(count: number): string {
  return count === 0 ? NOTICES_TEXTS.title : `${NOTICES_TEXTS.title}: ${count}`;
}

function SoundSwitch() {
  const id = useId();
  const isOn = useNoticeSoundOn();
  return (
    <div className="flex items-center justify-between gap-4 border-t pt-3 max-md:min-h-14">
      <div className="flex-1">
        <label htmlFor={id} className="block max-md:pt-2.5 max-sm:text-base">
          {NOTICES_TEXTS.sound}
        </label>
        <p id={`${id}-scope`} className="text-muted-foreground max-md:pb-2.5">
          {NOTICES_TEXTS.soundScope}
        </p>
      </div>
      <Switch
        id={id}
        aria-describedby={`${id}-scope`}
        checked={isOn}
        onCheckedChange={(on) => {
          setNoticeSoundOn(on);
          if (on) void allowNoticeTones();
        }}
      />
    </div>
  );
}

export type PurgeReading = { isScheduled: boolean; readAt: number };

const PURGE_NOT_READ: PurgeReading = { isScheduled: false, readAt: 0 };

export function NoticeBell({
  kind,
  membership,
  purge = PURGE_NOT_READ,
}: {
  kind: CompanyKind;
  membership: Membership;
  purge?: PurgeReading;
}) {
  const companyId = useActiveCompany()?.company.id ?? "";
  const sources = [
    useCertificateNotices(membership.role === "owner"),
    useWeighingNotices(kind, membership),
    usePurchaseNotices(membership),
    useReopenNotices(membership),
  ];
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const titleId = useId();
  const [open, setOpen] = useState(false);
  const target = useRef<string | null>(null);
  const notices = sources.flatMap((source) => source.notices);

  const focusTarget = (event?: Event) => {
    const link = target.current === null ? null : document.getElementById(noticeLinkId(target.current));
    if (event || link) target.current = null;
    if (!link) return;
    event?.preventDefault();
    link.focus();
  };
  const openAt = (noticeId: string) => {
    target.current = noticeId;
    setOpen(true);
    focusTarget();
  };

  const toastArrivals = useNoticeToast(notices, openAt);
  const { isMoving, stopMoving } = useNoticeSound(
    companyId,
    [
      ...sources.flatMap((source) => source.signals),
      { id: PURGE_SIGNAL, count: purge.isScheduled ? 1 : 0, tone: "urgent", readAt: purge.readAt },
    ],
    toastArrivals,
  );

  const failed = sources.filter((source) => source.hasFailed);
  const isLoading = sources.some((source) => source.isLoading);
  const label = noticesLabel(notices.length);

  const trigger = (
    <Button type="button" variant="ghost" size="icon" aria-label={label} title={label} className="relative max-md:size-11">
      <Bell
        aria-hidden="true"
        className={cn("origin-top text-muted-foreground", isMoving && "motion-safe:animate-bell")}
        onAnimationEnd={stopMoving}
      />
      {notices.length > 0 ? (
        <Badge aria-hidden="true" className="absolute top-0 right-0 min-w-5 px-1 tabular-nums md:-top-1 md:-right-1">
          {notices.length}
        </Badge>
      ) : null}
    </Button>
  );

  const content = (
    <div className="flex flex-col gap-3">
      {notices.length > 0 ? <NoticeList notices={notices} onFollow={() => setOpen(false)} /> : null}
      {failed.length > 0 ? (
        <Button
          type="button"
          variant="outline"
          size="sm"
          className="h-auto min-h-9 rounded-xl whitespace-normal max-md:min-h-11"
          onClick={() => failed.forEach((source) => source.retry())}
        >
          {NOTICES_TEXTS.error}
        </Button>
      ) : null}
      {notices.length === 0 && failed.length === 0 ? (
        <div className="flex flex-col items-center gap-2 py-6 text-center text-muted-foreground max-sm:text-base">
          {isLoading ? <Spinner role={undefined} aria-label={undefined} aria-hidden="true" /> : <Bell aria-hidden="true" className="size-5" />}
          <p>{isLoading ? NOTICES_TEXTS.loading : NOTICES_TEXTS.empty}</p>
        </div>
      ) : null}
      <SoundSwitch />
    </div>
  );

  if (!isDesktop) {
    return (
      <Sheet open={open} onOpenChange={setOpen}>
        <SheetTrigger asChild>{trigger}</SheetTrigger>
        <SheetContent side="bottom" aria-describedby={undefined} onOpenAutoFocus={focusTarget}>
          <SheetHeader>
            <SheetTitle>{NOTICES_TEXTS.title}</SheetTitle>
          </SheetHeader>
          <div className="px-4 pb-4">{content}</div>
        </SheetContent>
      </Sheet>
    );
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>{trigger}</PopoverTrigger>
      <PopoverContent
        align="end"
        aria-labelledby={titleId}
        onOpenAutoFocus={focusTarget}
        className="max-h-(--radix-popover-content-available-height) w-96 max-w-[calc(100vw-2rem)] gap-3 overflow-y-auto"
      >
        <h2 id={titleId} className="font-heading text-base font-semibold">
          {NOTICES_TEXTS.title}
        </h2>
        {content}
      </PopoverContent>
    </Popover>
  );
}
