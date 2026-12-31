"use client";

import { useQuery } from "@tanstack/react-query";
import { Info, TriangleAlert, XCircle } from "lucide-react";
import Link from "next/link";

import { BANNER_ACTION_CLASSES, ShellBanner } from "@/components/shared/shell-banner";
import { Button } from "@/components/ui/button";
import { formatDate, toCalendarDate } from "@/lib/formatters";
import {
  FISCAL_PROFILE_STALE_TIME,
  fetchFiscalProfile,
  fiscalProfileKeys,
} from "@/lib/records/fiscal-profile";
import { CERTIFICATE_UPLOAD_HREF } from "@/lib/routes";
import { useNow } from "@/lib/use-now";

export const CERTIFICATE_BANNER_ACTION = "Enviar novo certificado";
export const CERTIFICATE_NOTICE_DAYS = 30;
const LOUD_DAYS = 7;
const DAY_MS = 86_400_000;

export type CertificateNotice = {
  variant: "info" | "warning" | "destructive";
  text: string;
};

function calendarDays(from: string, to: string): number {
  return Math.round((Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`)) / DAY_MS);
}

export function certificateNotice(expiresAt: string, now: number): CertificateNotice | null {
  const date = formatDate(expiresAt);
  if (now >= Date.parse(expiresAt)) {
    return {
      variant: "destructive",
      text: `O certificado digital venceu em ${date} e a companhia não pode emitir notas fiscais.`,
    };
  }
  const days = calendarDays(toCalendarDate(new Date(now)), toCalendarDate(new Date(expiresAt)));
  if (days > CERTIFICATE_NOTICE_DAYS) return null;
  if (days <= 0) return { variant: "warning", text: `O certificado digital vence hoje (${date}).` };
  if (days === 1) return { variant: "warning", text: `O certificado digital vence amanhã (${date}).` };
  return {
    variant: days > LOUD_DAYS ? "info" : "warning",
    text: `O certificado digital vence em ${days} dias (${date}).`,
  };
}

const ICONS = { info: Info, warning: TriangleAlert, destructive: XCircle } as const;

export function CertificateExpiryBanner() {
  const now = useNow();
  const profile = useQuery({
    queryKey: fiscalProfileKeys.detail(),
    queryFn: ({ signal }) => fetchFiscalProfile({ signal }),
    staleTime: FISCAL_PROFILE_STALE_TIME,
    retry: false,
  });
  const expiresAt = profile.data?.certificate?.expires_at;
  if (!expiresAt || now === 0) return null;
  const notice = certificateNotice(expiresAt, now);
  if (!notice) return null;

  return (
    <ShellBanner
      variant={notice.variant}
      icon={ICONS[notice.variant]}
      action={
        <Button asChild variant="outline" size="sm" className={BANNER_ACTION_CLASSES}>
          <Link href={CERTIFICATE_UPLOAD_HREF}>{CERTIFICATE_BANNER_ACTION}</Link>
        </Button>
      }
    >
      {notice.text}
    </ShellBanner>
  );
}
