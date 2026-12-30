import { useCallback, useEffect, useRef, useState } from "react";

import type { NoticeSignal } from "@/components/shared/notice-source";
import type { NoticeArrival } from "@/components/shared/use-notice-toast";
import { OFFLINE_SIGNAL, joinNoticeSounds, soundFor, type Rise } from "@/lib/notice-sound";
import { useNoticeSoundOn } from "@/lib/notice-sound-setting";
import { allowNoticeTones } from "@/lib/notice-tones";
import { useOnlineStatus } from "@/lib/use-online-status";

const GESTURES = ["click", "keydown"] as const;
export const PURGE_SIGNAL = "purge";

type Reading = Pick<NoticeSignal, "count" | "items">;

function arrivedSince(before: Reading, { count, items }: Reading, key: string): Pick<Rise, "key" | "count">[] {
  const { items: known } = before;
  if (items && known) {
    return items.filter((item) => !known.includes(item)).map((item) => ({ key: `${key}:${item}`, count: 1 }));
  }
  return count > before.count ? [{ key, count }] : [];
}

function useAllowedTones(): void {
  const isOn = useNoticeSoundOn();
  useEffect(() => {
    if (!isOn) return;
    const allow = () => void allowNoticeTones();
    for (const gesture of GESTURES) window.addEventListener(gesture, allow, true);
    return () => {
      for (const gesture of GESTURES) window.removeEventListener(gesture, allow, true);
    };
  }, [isOn]);
}

export function useNoticeSound(
  companyId: string,
  signals: NoticeSignal[],
  onArrival: (arrivals: NoticeArrival[]) => void,
) {
  const isOnline = useOnlineStatus();
  const seen = useRef(new Map<string, Reading & { at: number }>());
  const [isMoving, setIsMoving] = useState(false);
  const read = JSON.stringify(signals);

  useAllowedTones();
  useEffect(() => joinNoticeSounds(), []);

  useEffect(() => {
    const now = Date.now();
    const current: NoticeSignal[] = [
      ...(JSON.parse(read) as NoticeSignal[]),
      { id: OFFLINE_SIGNAL, count: isOnline ? 0 : 1, tone: "urgent", readAt: now },
    ];
    const rises: Rise[] = [];
    const arrivals: NoticeArrival[] = [];
    for (const { id, count, items, tone, readAt, toastFor, toastTitle } of current) {
      if (readAt === 0) continue;
      const before = seen.current.get(id);
      seen.current.set(id, { count, items, at: readAt });
      if (!before) continue;
      const key = id === OFFLINE_SIGNAL ? id : `${companyId}:${id}`;
      for (const arrived of arrivedSince(before, { count, items }, key)) {
        const rise: Rise = { ...arrived, tone, lowerAt: before.at, at: now };
        rises.push(rise);
        if (toastFor) arrivals.push({ ...rise, noticeId: toastFor, toastTitle });
      }
    }
    if (rises.length === 0) return;
    soundFor(rises);
    if (arrivals.length > 0) onArrival(arrivals);
    if (rises.every(({ key }) => key === OFFLINE_SIGNAL || key === `${companyId}:${PURGE_SIGNAL}`)) return;
    const frame = window.requestAnimationFrame(() => setIsMoving(true));
    return () => window.cancelAnimationFrame(frame);
  }, [read, isOnline, companyId, onArrival]);

  const stopMoving = useCallback(() => setIsMoving(false), []);
  return { isMoving, stopMoving };
}
