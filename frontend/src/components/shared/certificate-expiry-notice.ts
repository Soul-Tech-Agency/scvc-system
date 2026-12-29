import { useQuery } from "@tanstack/react-query";

import { noticeSource, type AppNotice, type NoticeSource } from "@/components/shared/notice-source";
import { formatDate, toCalendarDate } from "@/lib/formatters";
import {
  FISCAL_PROFILE_STALE_TIME,
  fetchFiscalProfile,
  fiscalProfileKeys,
  type FiscalProfile,
} from "@/lib/records/fiscal-profile";
import { CERTIFICATE_UPLOAD_HREF } from "@/lib/routes";
import { useNow } from "@/lib/use-now";

export const CERTIFICATE_NOTICE_DAYS = 30;
export const CERTIFICATE_SOON_DAYS = 7;
const DAY_MS = 86_400_000;

export type CertificateNotice = Pick<AppNotice, "title" | "detail"> & { isUrgent: boolean; isSoon: boolean };

const EXPIRING = { isUrgent: false, title: "Certificado digital vencendo" } as const;

function daysLeftText(days: number): string {
  if (days <= 0) return "Vence hoje";
  return days === 1 ? "Vence amanhã" : `Vence em ${days} dias`;
}

function calendarDays(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / DAY_MS);
}

export function certificateNotice(expiresAt: string, now: number): CertificateNotice | null {
  if (now >= Date.parse(expiresAt)) {
    return {
      isUrgent: true,
      isSoon: false,
      title: "Certificado digital vencido",
      detail: `Venceu em ${formatDate(expiresAt)}. A companhia não pode emitir notas fiscais.`,
    };
  }
  const days = calendarDays(toCalendarDate(new Date(now)), toCalendarDate(new Date(expiresAt)));
  if (days > CERTIFICATE_NOTICE_DAYS) return null;
  if (days > CERTIFICATE_SOON_DAYS) return { ...EXPIRING, isSoon: false, detail: daysLeftText(days) };
  return { ...EXPIRING, isSoon: true, detail: `${daysLeftText(days)}, em ${formatDate(expiresAt)}` };
}

export function useCertificateNotices(isOwner: boolean): NoticeSource {
  const now = useNow();
  const profile = useQuery({
    queryKey: fiscalProfileKeys.detail(),
    queryFn: ({ signal }) => fetchFiscalProfile({ signal }),
    staleTime: FISCAL_PROFILE_STALE_TIME,
    retry: false,
    enabled: isOwner,
  });
  const noticeOf = (data: FiscalProfile) => {
    const expiresAt = data?.certificate?.expires_at;
    return expiresAt && now !== 0 ? certificateNotice(expiresAt, now) : null;
  };
  return noticeSource(
    profile,
    isOwner,
    (data) => {
      const notice = noticeOf(data);
      if (!notice) return [];
      return [{ id: "certificate", category: "invoices", ...notice, href: CERTIFICATE_UPLOAD_HREF }];
    },
    (data, readAt) => {
      const notice = noticeOf(data);
      const seenAt = Math.min(readAt, now);
      return [
        { id: "certificate", count: notice ? 1 : 0, tone: "notice", readAt: seenAt },
        { id: "certificate-expired", count: notice?.isUrgent ? 1 : 0, tone: "urgent", readAt: seenAt },
      ];
    },
  );
}
