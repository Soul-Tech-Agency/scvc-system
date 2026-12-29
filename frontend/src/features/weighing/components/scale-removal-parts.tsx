"use client";

import { CircleHelp, Hourglass, Info, Pin, Trash2, TriangleAlert, type LucideIcon } from "lucide-react";
import Link from "next/link";
import type { ReactNode } from "react";

import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";

import type { ScaleRemoval, TicketLink } from "../api/scale-removals";
import { MONTH_CLOSED } from "../lib/closed-month";
import { scaleHref } from "../lib/labels";
import {
  REASON_PENDING,
  deletionReasonLabel,
  isReasonPending,
  linkAmountText,
  linkChips,
  linkTarget,
  reasonAuthor,
  reviewReasonText,
  scaleBadgeLook,
  type ScaleBadgeLook,
} from "../lib/scale-removal";

const ICONS: Readonly<Record<ScaleBadgeLook["icon"], LucideIcon>> = {
  hourglass: Hourglass,
  alert: TriangleAlert,
  trash: Trash2,
  pin: Pin,
};

export function ScaleRemovalBadge({
  removal,
  short = false,
}: {
  removal: Pick<ScaleRemoval, "status" | "outcome"> | null;
  short?: boolean;
}) {
  const look = scaleBadgeLook(removal);
  if (!look) return null;
  const icon = ICONS[look.icon];
  if (!short) return <StatusBadge variant={look.variant} icon={icon} label={look.label} />;
  return (
    <span className="inline-flex flex-col items-start">
      <StatusBadge variant={look.variant} icon={icon} label={look.short} />
      {look.detail ? <span className="text-xs text-muted-foreground">{look.detail}</span> : null}
    </span>
  );
}

export function ReasonPendingBadge() {
  return <StatusBadge variant="warning" icon={CircleHelp} label={REASON_PENDING} />;
}

export function ScaleRemovalMarks({ removal, short = false }: { removal: ScaleRemoval | null; short?: boolean }) {
  return (
    <>
      <ScaleRemovalBadge removal={removal} short={short} />
      {isReasonPending(removal) ? <ReasonPendingBadge /> : null}
    </>
  );
}

function LinkChip({ link, text }: { link: TicketLink; text: string }) {
  const target = linkTarget(link);
  const allowed = useCan(target?.permission ?? "");
  const amount = linkAmountText(link);
  const label = amount ? `${text} · ${amount}` : text;
  if (target && allowed) {
    return (
      <Badge asChild variant="outline">
        <Link href={target.href} className="max-md:min-h-11">
          {label}
        </Link>
      </Badge>
    );
  }
  return <Badge variant="outline">{label}</Badge>;
}

export function LinkChips({ links }: { links: readonly TicketLink[] }) {
  if (links.length === 0) return null;
  return (
    <ul className="flex flex-wrap gap-1.5">
      {links.flatMap((link, index) =>
        linkChips(link).map((text) => (
          <li key={`${link.kind}-${link.record_id ?? index}-${text}`}>
            <LinkChip link={link} text={text} />
          </li>
        )),
      )}
    </ul>
  );
}

export function ReviewReasons({
  removal,
  stockRejection,
  scaleId,
  monthClosed,
}: {
  monthClosed?: ReactNode;
  removal: { reasons: readonly string[]; links?: readonly TicketLink[] };
  stockRejection: string | null;
  scaleId: string | null;
}) {
  const owner = useIsOwner();
  const links = removal.links ?? [];
  const merchant = useActiveCompany()?.company.kind === "grain_merchant";
  return (
    <ul className="flex flex-col gap-1.5 text-sm">
      {removal.reasons.map((code) => {
        const { text, known } = reviewReasonText(code, stockRejection);
        const withChips = code === "linked" || code === "linked_after_reversal";
        return (
          <li key={code} className="flex flex-col gap-1.5">
            <span className={known ? "flex items-start gap-2" : "flex items-start gap-2 text-muted-foreground"}>
              <Info aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
              <span>
                {code === MONTH_CLOSED && monthClosed ? monthClosed : text}
                {code === "auto_off" && owner && merchant && scaleId !== null ? (
                  <>
                    {" "}
                    <TextLink href={scaleHref(scaleId)}>Ligar em Balanças</TextLink>
                  </>
                ) : null}
              </span>
            </span>
            {withChips ? <LinkChips links={links} /> : null}
            {code === "insufficient_stock" ? (
              <span>
                <Badge variant="outline">Grão já consumido</Badge>
              </span>
            ) : null}
          </li>
        );
      })}
    </ul>
  );
}

export function RemovalReasonLine({
  removal,
  ticketCode,
  onOpen,
}: {
  removal: ScaleRemoval;
  ticketCode: string;
  onOpen?: () => void;
}) {
  const canUpdate = useCan("ticket:update");
  if (removal.status === "returned") return null;
  if (removal.reason === null) {
    return (
      <div className="flex flex-wrap items-center gap-2 text-sm">
        <span>Motivo da exclusão:</span>
        <ReasonPendingBadge />
        {canUpdate && onOpen ? (
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="max-md:h-11"
            aria-label={`Informar motivo: ticket ${ticketCode}`}
            onClick={onOpen}
          >
            Informar motivo
          </Button>
        ) : null}
      </div>
    );
  }
  const author = reasonAuthor(removal);
  return (
    <div className="flex flex-col gap-1 text-sm">
      <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
        <span>{`Motivo da exclusão: ${deletionReasonLabel(removal.reason)}`}</span>
        {author ? <span className="text-muted-foreground">{author}</span> : null}
        {canUpdate && onOpen ? (
          <Button
            type="button"
            variant="ghost"
            size="sm"
            className="max-md:h-11"
            aria-label={`Alterar motivo: ticket ${ticketCode}`}
            onClick={onOpen}
          >
            Alterar
          </Button>
        ) : null}
      </div>
      {removal.reason === "other" && removal.reason_note ? (
        <p className="whitespace-pre-wrap break-words">{removal.reason_note}</p>
      ) : null}
    </div>
  );
}
