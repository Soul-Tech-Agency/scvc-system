"use client";

import { ChevronDown } from "lucide-react";
import type { Ref } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyValue, Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { formatCalendarDate } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";

import type { CardAccountPreview, UndecidedMovement } from "../api/card-accounts";
import { CARD_PREVIEW_TEXTS as TEXTS, firstMovementsText, undecidedReasonText } from "../lib/card-preview-texts";
import { statementPeriodPath } from "../lib/paths";
import { shortText } from "../lib/text-limits";

const helper = createDataTableColumnHelper<UndecidedMovement>();
const COLUMNS = helper.columns([
  helper.display({
    id: "date",
    header: TEXTS.date,
    cell: (info) => formatCalendarDate(info.row.original.occurred_on),
  }),
  helper.display({
    id: "description",
    header: TEXTS.description,
    meta: { className: "whitespace-normal wrap-anywhere" },
    cell: (info) => shortText(info.row.original.description),
  }),
  helper.display({
    id: "reason",
    header: TEXTS.reason,
    meta: { className: "whitespace-normal" },
    cell: (info) => undecidedReasonText(info.row.original.reason),
  }),
  helper.display({
    id: "in",
    header: TEXTS.moneyIn,
    meta: { align: "right" },
    cell: ({ row: { original } }) => (original.direction === "in" ? <Money value={original.amount} /> : <EmptyValue />),
  }),
  helper.display({
    id: "out",
    header: TEXTS.moneyOut,
    meta: { align: "right" },
    cell: ({ row: { original } }) => (original.direction === "in" ? <EmptyValue /> : <Money value={original.amount} />),
  }),
]);

export function UndecidedMovements({
  account,
  open,
  onOpenChange,
  triggerRef,
}: {
  account: CardAccountPreview;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  triggerRef: Ref<HTMLButtonElement>;
}) {
  const movements = account.undecided_movements;
  const count = account.undecided?.count ?? 0;
  const until = movements.reduce(
    (latest, movement) => (movement.occurred_on > latest ? movement.occurred_on : latest),
    todayInBrasilia(),
  );
  return (
    <Collapsible open={open} onOpenChange={onOpenChange}>
      <CollapsibleTrigger asChild>
        <Button ref={triggerRef} type="button" variant="ghost" className="-ml-3 max-md:h-11">
          <ChevronDown aria-hidden="true" className={open ? "rotate-180" : undefined} />
          {TEXTS.seeUndecided}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-3 pt-2">
        <DataTable<UndecidedMovement>
          caption={TEXTS.undecided}
          columns={COLUMNS}
          data={movements}
          getRowId={(movement) => movement.transaction_id}
          isPending={false}
          empty={null}
          mobileRow={(movement) => (
            <div className="flex flex-col gap-1 text-sm">
              <span className="font-medium wrap-anywhere">{shortText(movement.description)}</span>
              <span className="text-muted-foreground">
                {`${formatCalendarDate(movement.occurred_on)} · ${undecidedReasonText(movement.reason)}`}
              </span>
              <span className="flex justify-between gap-3">
                <span>{movement.direction === "in" ? TEXTS.moneyIn : TEXTS.moneyOut}</span>
                <Money value={movement.amount} />
              </span>
            </div>
          )}
        />
        {count > movements.length ? <p>{firstMovementsText(movements.length, count)}</p> : null}
        <p className="text-muted-foreground">{TEXTS.notGuessed}</p>
        <TextLink
          href={statementPeriodPath(account.account_id, account.starts_on, until)}
          className="self-start max-md:py-3"
        >
          {TEXTS.seeStatement}
        </TextLink>
      </CollapsibleContent>
    </Collapsible>
  );
}
