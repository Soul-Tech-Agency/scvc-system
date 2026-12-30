import { useCallback, useEffect, useRef } from "react";
import { toast } from "sonner";

import type { AppNotice } from "@/components/shared/notice-source";
import { GATHER_MS, holdTurn, inTurn, isUnknown, type Heard, type Rise } from "@/lib/notice-sound";

export const NOTICE_TOAST_MS = 8_000;
export const NOTICE_TOAST_ACTION = "Ver avisos";
const CHANNEL = "avisos-na-tela";

export type NoticeArrival = Rise & { noticeId: string; toastTitle?: string };

function toastText(titles: string[]): string {
  return titles.length === 1 ? `${titles[0]}.` : `${titles.length} avisos novos.`;
}

function letToastGiveFocusBack(): void {
  if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
}

export function useNoticeToast(notices: AppNotice[], openAt: (noticeId: string) => void) {
  const latest = useRef({ notices, openAt });
  const receive = useRef<(arrivals: NoticeArrival[]) => void>(() => undefined);

  useEffect(() => {
    latest.current = { notices, openAt };
  });

  useEffect(() => {
    let waiting: NoticeArrival[] = [];
    let timer: number | null = null;
    let isGone = false;
    const shown = new Map<string, Heard>();
    const toasts: Array<string | number> = [];
    const channel = typeof BroadcastChannel === "undefined" ? null : new BroadcastChannel(CHANNEL);
    const remember = (entries: Heard[]) => {
      for (const entry of entries) shown.set(entry.key, entry);
    };
    if (channel) channel.onmessage = (event: MessageEvent<Heard[]>) => remember(event.data);

    const show = async () => {
      if (isGone) return;
      const fresh = waiting.filter((arrival) => isUnknown(arrival, shown.get(arrival.key)));
      waiting = [];
      const arrived = latest.current.notices.filter(({ id }) => fresh.some(({ noticeId }) => noticeId === id));
      if (arrived.length === 0) return;
      const written = new Map(fresh.map(({ noticeId, toastTitle }) => [noticeId, toastTitle]));
      const at = Date.now();
      const entries = fresh.map(({ key, count }) => ({ key, count, at }));
      remember(entries);
      channel?.postMessage(entries);
      toasts.push(
        toast.warning(toastText(arrived.map(({ id, title }) => written.get(id) ?? title)), {
          duration: NOTICE_TOAST_MS,
          closeButton: true,
          action: {
            label: NOTICE_TOAST_ACTION,
            onClick: () => {
              letToastGiveFocusBack();
              latest.current.openAt(arrived[0].id);
            },
          },
        }),
      );
      if (navigator.locks) await holdTurn();
    };

    const flush = () => {
      if (timer !== null) window.clearTimeout(timer);
      timer = null;
      if (document.visibilityState === "hidden" || waiting.length === 0) return;
      inTurn(CHANNEL, show).catch(() => undefined);
    };

    receive.current = (arrivals) => {
      waiting.push(...arrivals);
      if (document.visibilityState !== "hidden") timer ??= window.setTimeout(flush, GATHER_MS);
    };
    document.addEventListener("visibilitychange", flush);
    return () => {
      isGone = true;
      if (timer !== null) window.clearTimeout(timer);
      document.removeEventListener("visibilitychange", flush);
      channel?.close();
      for (const id of toasts) toast.dismiss(id);
    };
  }, []);

  return useCallback((arrivals: NoticeArrival[]) => receive.current(arrivals), []);
}
