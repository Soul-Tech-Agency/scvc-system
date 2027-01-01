"use client";

import { useState } from "react";

import { Button } from "@/components/ui/button";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { useCan } from "@/lib/account/active-company-context";
import { formatDate, formatMoney } from "@/lib/formatters";
import type { Movement } from "@/lib/records/movements";

import type { InputPurchase } from "../api/input-purchases";
import type { MovementPage } from "../api/stock";
import {
  awaitsAnyReceipt,
  awaitsStock,
  closedSentence,
  itemNames,
  lineOf,
  quantityText,
  receiptEntry,
  undoneOf,
  undoneSentence,
  type InputClosing,
  type InputReceipt,
} from "../lib/input-delivery";
import { INPUT_DELIVERY_LABELS } from "../lib/labels";
import {
  CloseInputRestDialog,
  INPUT_REST_TEXTS,
  ReopenInputRestDialog,
  hasMissing,
  type ReopenTarget,
} from "./input-rest-dialogs";
import { RECEIVE_TEXTS } from "./receive-input-dialog";

export const DELIVERY_TEXTS = {
  title: "Entrega",
  receipts: "Recebimentos",
  none: "Nada foi recebido ainda.",
  awaitingStock: "Aguardando o estoque",
  undo: "Estornar recebimento",
};

type Line = { name: string; unit: string | null };

export type UndoReceipt = (receipt: InputReceipt, entry: Movement) => void;

function excessText(receipt: InputReceipt, lineOfItem: (line: number) => Line, single: boolean): string | null {
  const parts = receipt.items
    .filter((item) => item.excess > 0)
    .map((item) => {
      const { name, unit } = lineOfItem(item.line);
      return `${quantityText(item.excess, unit)}${single ? "" : ` de ${name}`}`;
    });
  if (parts.length === 0) return null;
  return `A mais: ${parts.join("; ")}.${receipt.excess_reason ? ` Motivo: ${receipt.excess_reason}` : ""}`;
}

function Closing({
  closing,
  name,
  unit,
  onReopen,
}: {
  closing: InputClosing;
  name: string;
  unit: string | null;
  onReopen: ((target: ReopenTarget) => void) | null;
}) {
  const priced = useCan("input_purchase:read");
  return (
    <li>
      <p>{`Não veio: ${quantityText(closing.quantity, unit)}${priced ? `, ${formatMoney(closing.cost)}` : ""}`}</p>
      <p className="whitespace-pre-line">{closedSentence(closing)}</p>
      {closing.reopened ? (
        <p className="whitespace-pre-line">{undoneSentence("Estornado", closing.reopened)}</p>
      ) : onReopen ? (
        <>
          <p>{RECEIVE_TEXTS.closed(formatDate(closing.closed_at))}</p>
          <Button
            type="button"
            variant="outline"
            aria-label={`${INPUT_REST_TEXTS.reopen} de ${name}`}
            className="mt-1 max-md:h-11 max-sm:w-full"
            onClick={() => onReopen({ closing, name, unit })}
          >
            {INPUT_REST_TEXTS.reopen}
          </Button>
        </>
      ) : null}
    </li>
  );
}

function Receipt({
  receipt,
  purchase,
  movements,
  lineOfItem,
  onUndo,
}: {
  receipt: InputReceipt;
  purchase: InputPurchase;
  movements: MovementPage | undefined;
  lineOfItem: (line: number) => Line;
  onUndo: UndoReceipt | null;
}) {
  const undone = undoneOf(receipt, purchase);
  const excess = excessText(receipt, lineOfItem, purchase.items.length === 1);
  const entry = undone ? null : receiptEntry(receipt, movements);
  const day = formatDate(receipt.received_on);
  return (
    <li className="flex flex-col items-start gap-1 surface p-3 text-sm wrap-anywhere">
      <p className="font-medium">{[day, receipt.received_by_name].filter(Boolean).join(" · ")}</p>
      <ul className="tabular-nums">
        {receipt.items.map((item) => {
          const { name, unit } = lineOfItem(item.line);
          return <li key={item.line}>{`${name}: ${quantityText(item.quantity, unit)}`}</li>;
        })}
      </ul>
      {excess ? <p className="whitespace-pre-line">{excess}</p> : null}
      {undone ? <p className="whitespace-pre-line">{undoneSentence("Estornado", undone)}</p> : null}
      {!undone && awaitsStock(receipt, movements) ? <p>{DELIVERY_TEXTS.awaitingStock}</p> : null}
      {entry && onUndo ? (
        <Button
          type="button"
          variant="outline"
          aria-label={`${DELIVERY_TEXTS.undo} de ${day}`}
          className="mt-1 border-destructive text-destructive hover:text-destructive max-md:h-11 max-sm:w-full"
          onClick={() => onUndo(receipt, entry)}
        >
          {DELIVERY_TEXTS.undo}
        </Button>
      ) : null}
    </li>
  );
}

export function DeliverySection({
  purchase,
  movements,
  timedOut,
  onRefresh,
  onUndo,
  onRestChanged,
  onCloseAutoFocus,
}: {
  purchase: InputPurchase;
  movements: MovementPage | undefined;
  timedOut: boolean;
  onRefresh: () => void;
  onUndo: UndoReceipt | null;
  onRestChanged: () => void;
  onCloseAutoFocus: (event: Event) => void;
}) {
  const canReceive = useCan("input_receipt:create");
  const canChangeRest =
    canReceive && purchase.status === "registered" && !purchase.undone && purchase.version !== undefined;
  const [closing, setClosing] = useState(false);
  const [target, setTarget] = useState<ReopenTarget | null>(null);
  const [reopening, setReopening] = useState(false);
  const reopen = (next: ReopenTarget) => {
    setTarget(next);
    setReopening(true);
  };
  const names = itemNames(purchase.items);
  const receipts = purchase.receipts ?? [];
  const closingsOf = (line: number) => (purchase.closings ?? []).filter((closing) => closing.line === line);
  const lineOfItem = (line: number): Line => {
    const at = purchase.items.findIndex((item, index) => lineOf(item, index) === line);
    return { name: names[at] ?? `Item ${line}`, unit: purchase.items[at]?.product_unit ?? null };
  };
  return (
    <section aria-labelledby="entrega" className="flex flex-col gap-3">
      <h2 id="entrega" className="text-lg font-semibold">
        {DELIVERY_TEXTS.title}
      </h2>
      <ul aria-labelledby="entrega" className="flex flex-col gap-3">
        {purchase.items.map((item, index) => (
          <li key={lineOf(item, index)} className="flex flex-col gap-1 text-sm tabular-nums wrap-anywhere">
            <p className="font-medium">{names[index]}</p>
            <p>
              {`Comprado ${quantityText(item.quantity, item.product_unit)} · Recebido ${quantityText(item.received_quantity ?? 0, item.product_unit)}`}
            </p>
            {(item.missing_quantity ?? 0) > 0 ? (
              <p>{`${INPUT_DELIVERY_LABELS.awaiting}: ${quantityText(item.missing_quantity ?? 0, item.product_unit)}`}</p>
            ) : null}
            {closingsOf(lineOf(item, index)).length > 0 ? (
              <ul aria-label={`O que não veio de ${names[index]}`} className="flex flex-col gap-2">
                {closingsOf(lineOf(item, index)).map((each) => (
                  <Closing
                    key={each.id}
                    closing={each}
                    name={names[index]}
                    unit={item.product_unit}
                    onReopen={canChangeRest ? reopen : null}
                  />
                ))}
              </ul>
            ) : null}
          </li>
        ))}
      </ul>
      {canChangeRest && hasMissing(purchase) ? (
        <Button
          type="button"
          variant="outline"
          className="self-start max-md:h-11 max-sm:w-full"
          onClick={() => setClosing(true)}
        >
          {INPUT_REST_TEXTS.close}
        </Button>
      ) : null}
      <CloseInputRestDialog
        purchase={purchase}
        open={closing}
        onOpenChange={setClosing}
        onDone={onRestChanged}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <ReopenInputRestDialog
        purchase={purchase}
        target={target}
        open={reopening}
        onOpenChange={setReopening}
        onDone={onRestChanged}
        onCloseAutoFocus={onCloseAutoFocus}
      />
      <h3 id="recebimentos" className="font-semibold">
        {DELIVERY_TEXTS.receipts}
      </h3>
      {receipts.length === 0 ? (
        <p className="text-sm">{DELIVERY_TEXTS.none}</p>
      ) : (
        <ul aria-labelledby="recebimentos" className="flex flex-col gap-3">
          {receipts.map((receipt) => (
            <Receipt
              key={receipt.id}
              receipt={receipt}
              purchase={purchase}
              movements={movements}
              lineOfItem={lineOfItem}
              onUndo={onUndo}
            />
          ))}
        </ul>
      )}
      {timedOut && awaitsAnyReceipt(purchase, movements) ? (
        <StillWaitingNotice who="O estoque" onRefresh={onRefresh} />
      ) : null}
    </section>
  );
}
