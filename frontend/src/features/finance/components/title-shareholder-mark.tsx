"use client";

import { useState, type ReactNode } from "react";

import { LabeledValue } from "@/components/shared/labeled-value";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { formatDate } from "@/lib/formatters";

import { shareholderMarkOf, useShareholderAccess } from "../api/shareholder-positions";
import type { TitleWithPaymentAccount } from "../api/titles";
import { partnerNameOf, shareholderPositionPath } from "../lib/shareholder-texts";
import type { RowAction } from "./row-actions";
import { MarkBillDialog, UnmarkBillDialog, type UnmarkTarget } from "./shareholder-dialogs";

export const TITLE_MARK_TEXTS = {
  mark: "Pago em nome do sócio",
  unmark: "Desmarcar",
  unpaid: "Dê baixa na conta antes de marcar.",
  since: (name: string, at: string) => `${name}, desde ${formatDate(at)}`,
  seePosition: "Ver a posição",
};

const NOT_MARKABLE_ORIGINS = ["employee_payment", "monthly_withholding", "intercompany_payable", "intercompany_refund_payable"];

export function useTitleShareholderMark(title: TitleWithPaymentAccount): {
  action: RowAction | null;
  row: ReactNode;
  dialogs: ReactNode;
} {
  const access = useShareholderAccess();
  const [marking, setMarking] = useState(false);
  const [unmarking, setUnmarking] = useState<UnmarkTarget | null>(null);
  const mark = shareholderMarkOf(title);
  const eligible =
    access.isGrainMerchant && title.kind === "payable" && !NOT_MARKABLE_ORIGINS.includes(title.origin);

  const openUnmark = () => {
    if (!mark) return;
    setUnmarking({
      markId: mark.id,
      titleId: title.id,
      description: title.description,
      amount: title.settled_amount,
      partnerName: mark.partner_name,
    });
  };

  let action: RowAction | null = null;
  if (eligible && access.canMark) {
    action = mark
      ? { kind: "select", label: TITLE_MARK_TEXTS.unmark, onSelect: openUnmark }
      : {
          kind: "select",
          label: TITLE_MARK_TEXTS.mark,
          onSelect: () => setMarking(true),
          disabledHint: title.settled_amount > 0 ? null : TITLE_MARK_TEXTS.unpaid,
        };
  }

  const row =
    eligible && mark && (access.isOwner || access.canRead) ? (
      <LabeledValue
        label={TITLE_MARK_TEXTS.mark}
        value={
          <span className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <span>{TITLE_MARK_TEXTS.since(partnerNameOf(mark.partner_name), mark.marked_at)}</span>
            {access.canRead ? (
              <TextLink href={shareholderPositionPath(mark.partner_id)}>{TITLE_MARK_TEXTS.seePosition}</TextLink>
            ) : null}
          </span>
        }
        action={
          access.canMark ? (
            <Button
              type="button"
              variant="outline"
              size="sm"
              aria-label={`Desmarcar a conta ${title.description}`}
              className="max-sm:h-11"
              onClick={openUnmark}
            >
              {TITLE_MARK_TEXTS.unmark}
            </Button>
          ) : undefined
        }
      />
    ) : null;

  const payee = title.partner_name;
  const dialogs = eligible ? (
    <>
      <MarkBillDialog
        open={marking}
        onOpenChange={setMarking}
        titleId={title.id}
        description={payee ? `${title.description} · ${payee}` : title.description}
      />
      <UnmarkBillDialog
        target={unmarking}
        onOpenChange={(open) => {
          if (!open) setUnmarking(null);
        }}
      />
    </>
  ) : null;

  return { action, row, dialogs };
}
