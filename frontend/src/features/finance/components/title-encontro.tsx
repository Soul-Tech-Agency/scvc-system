"use client";

import { ArrowLeftRight, TriangleAlert, Undo2 } from "lucide-react";
import { useRef, useState, type RefObject } from "react";

import { Money } from "@/components/shared/formatted-values";
import { LabeledValue } from "@/components/shared/labeled-value";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { formatDate } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import {
  canOfferEncontro,
  encontroOffsetOf,
  isLiveEncontro,
  liveEncontroAmount,
  type EncontroTitle,
  type SettlementEncontroOffset,
} from "../api/encontros";
import { ENCONTRO_DIALOG_TEXTS, ENCONTRO_LABEL, ENCONTRO_MARK_TEXTS as TEXTS, ENCONTRO_REVERSE_TEXTS } from "../lib/encontro-texts";
import type { TitleKind } from "../lib/labels";
import { memberName } from "../lib/not-charged-texts";
import { titleHref } from "../lib/paths";
import { EncontroDialog } from "./encontro-dialog";
import { EncontroReverseDialog, type EncontroReverseTarget } from "./encontro-reverse-dialog";
import type { RowAction } from "./row-actions";

type MarkSettlement = {
  id: string;
  kind: string;
  offset: unknown;
  deleted_at: string | null;
  amount: number;
  installment_number: number;
  settled_on: string;
};

export function encontroRowId(offsetId: string): string {
  return `encontro-${offsetId}`;
}

export function EncontroBadge() {
  return <StatusBadge variant="outline" icon={ArrowLeftRight} label={ENCONTRO_LABEL} />;
}

export function CompensationBadge() {
  return <StatusBadge variant="secondary" icon={ArrowLeftRight} label={TEXTS.compensation} />;
}

export function isOtherPurposeOffset(settlement: { kind: string; offset: unknown }): boolean {
  if (settlement.kind !== "offset" || settlement.offset === null || typeof settlement.offset !== "object") return false;
  const purpose = (settlement.offset as SettlementEncontroOffset).purpose;
  return purpose !== undefined && purpose !== "barter" && purpose !== "encontro";
}

function CounterpartLine({ offset }: { offset: SettlementEncontroOffset }) {
  const canRead = useCan("title:read");
  const counterpart = offset.counterpart;
  if (!counterpart) return <>{TEXTS.otherTitle}</>;
  const prefix = TEXTS.linePrefix[counterpart.kind];
  const description = `“${counterpart.description}”`;
  return (
    <>
      {`${prefix} `}
      {canRead ? (
        <TextLink href={titleHref(counterpart.title_id, counterpart.kind)}>{description}</TextLink>
      ) : (
        description
      )}
      {`, parcela ${counterpart.installment_number}`}
    </>
  );
}

export function EncontroDetails({ settlement, id }: { settlement: MarkSettlement; id?: string }) {
  const offset = encontroOffsetOf(settlement);
  if (!offset) return null;
  return (
    <span id={id} className="flex flex-col gap-1 text-sm wrap-anywhere">
      <span>
        <CounterpartLine offset={offset} />
        {offset.reason ? ` · ${TEXTS.reason(offset.reason)}` : null}
      </span>
      {offset.reversed ? (
        <span className="text-muted-foreground">
          {TEXTS.reversedLine(memberName(offset.reversed.by_name), formatDate(offset.reversed.at), offset.reversed.reason)}
        </span>
      ) : null}
    </span>
  );
}

export function EncontroRowAction({
  settlement,
  canReverse,
  describedBy,
  wide,
  onReverse,
}: {
  settlement: MarkSettlement;
  canReverse: boolean;
  describedBy?: string;
  wide: boolean;
  onReverse: () => void;
}) {
  const offset = encontroOffsetOf(settlement);
  if (!offset) return null;
  if (offset.reversed || settlement.deleted_at !== null) {
    return <StatusBadge variant="secondary" icon={Undo2} label={TEXTS.reversedBadge} className="shrink-0" />;
  }
  if (!canReverse) return null;
  return (
    <Button
      type="button"
      variant="outline"
      size={wide ? "default" : "sm"}
      aria-label={ENCONTRO_REVERSE_TEXTS.buttonName(settlement.settled_on, settlement.amount)}
      aria-describedby={describedBy}
      onClick={onReverse}
      className={cn(wide && "h-11 w-full")}
    >
      {ENCONTRO_REVERSE_TEXTS.reverse}
    </Button>
  );
}

export function EncontroIncludes({ amount }: { amount: number }) {
  if (amount <= 0) return null;
  return <span className="block text-sm text-muted-foreground tabular-nums">{TEXTS.includes(amount)}</span>;
}

export function useTitleEncontro(title: EncontroTitle, kind: TitleKind, settlementsHeading: RefObject<HTMLHeadingElement | null>) {
  const isOwner = useIsOwner();
  const canCreate = useCan("settlement:create");
  const done = useRef(false);
  const [opening, setOpening] = useState(false);
  const [reversing, setReversing] = useState<EncontroReverseTarget | null>(null);
  const settlements = title.settlements as MarkSettlement[];
  const live = liveEncontroAmount(settlements);
  const liveOffsets = settlements.filter((settlement) => isLiveEncontro(settlement));
  const canReverse = title.can_reverse_encontro ?? isOwner;

  const action: RowAction | null = canOfferEncontro(title, { canCreate, isOwner })
    ? {
        kind: "select",
        label: ENCONTRO_DIALOG_TEXTS.action,
        ariaLabel: ENCONTRO_DIALOG_TEXTS.action,
        onSelect: () => setOpening(true),
      }
    : null;

  const focusBaixas = (event: Event) => {
    if (!done.current) return;
    done.current = false;
    if (!settlementsHeading.current) return;
    event.preventDefault();
    settlementsHeading.current.focus();
  };

  const reverseOf = (settlement: MarkSettlement) => {
    const offset = encontroOffsetOf(settlement);
    if (!offset) return;
    const mine = title.description;
    const other = offset.counterpart?.description ?? TEXTS.otherTitle;
    setReversing({
      offsetId: offset.id,
      titleId: title.id,
      version: title.version,
      payableDescription: kind === "payable" ? mine : other,
      receivableDescription: kind === "payable" ? other : mine,
      settledOn: settlement.settled_on,
      amount: settlement.amount,
      partnerPurged: offset.partner_purged === true,
    });
  };

  const firstLive = liveOffsets[0] ? encontroOffsetOf(liveOffsets[0]) : null;
  const otherSettlements = settlements.some(
    (settlement) => settlement.deleted_at === null && !isLiveEncontro(settlement),
  );

  return {
    live,
    canReverse,
    hasEncontro: settlements.some((settlement) => encontroOffsetOf(settlement) !== null),
    hasLive: live > 0,
    removeHint: live > 0 && !otherSettlements ? TEXTS.removeHint : null,
    action,
    reverse: reverseOf,
    seal: live > 0 ? <StatusBadge variant="secondary" icon={ArrowLeftRight} label={TEXTS.seal(live)} /> : null,
    row:
      live > 0 ? (
        <LabeledValue
          label={TEXTS.ofWhich}
          value={
            <span className="text-muted-foreground">
              <Money value={live} />
            </span>
          }
        />
      ) : null,
    notice:
      title.origin_status === "reverted" && firstLive ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-1">
            <p>{TEXTS.notice}</p>
            <a href={`#${encontroRowId(firstLive.id)}`} className="font-medium underline-offset-4 hover:underline">
              {TEXTS.seeEncontro}
            </a>
          </AlertDescription>
        </Alert>
      ) : null,
    dialogs: (
      <>
        <EncontroDialog
          titleId={opening ? title.id : null}
          onOpenChange={setOpening}
          onDone={() => {
            done.current = true;
          }}
          onCloseAutoFocus={focusBaixas}
        />
        <EncontroReverseDialog
          target={reversing}
          onOpenChange={(open) => {
            if (!open) setReversing(null);
          }}
          onDone={() => {
            done.current = true;
          }}
          onCloseAutoFocus={focusBaixas}
        />
      </>
    ),
  };
}
