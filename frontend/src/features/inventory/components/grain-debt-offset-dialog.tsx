"use client";

import { useId, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { QuantityInput } from "@/components/shared/quantity-input";
import { Field, FieldLabel } from "@/components/ui/field";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { NumberFieldValue } from "@/lib/form-schemas";
import { notify } from "@/lib/notify";

import { useOffsetGrainDebt, useRefreshGrainDebts, type GrainDebt } from "../api/grain-debts";
import { debtLine, harvestName, offsetDoneText, OFFSET_TEXTS, sacks } from "../lib/grain-debts";

const ERROR_CODES = [
  "grain_debt_changed",
  "grain_debt_not_found",
  "grain_debt_exceeded",
  "insufficient_stock",
  "period_closed",
];

export function GrainDebtOffsetDialog({ debt, onClose }: { debt: GrainDebt; onClose: () => void }) {
  const offset = useOffsetGrainDebt();
  const refresh = useRefreshGrainDebts();
  const id = useId();
  const [index, setIndex] = useState(0);
  const source = debt.offset_sources[index];
  const most = Math.min(source.quantity, debt.open_quantity);
  const [quantity, setQuantity] = useState<NumberFieldValue>(most);
  const valid = typeof quantity === "number" && quantity > 0 && quantity <= most;
  const from = harvestName(source);

  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      variant="default"
      title={OFFSET_TEXTS.action}
      description={`${debtLine(debt)}. ${OFFSET_TEXTS.explain}`}
      confirmLabel={OFFSET_TEXTS.confirm}
      pendingLabel={OFFSET_TEXTS.pending}
      confirmDisabled={!valid}
      codes={ERROR_CODES}
      onError={() => void refresh()}
      onConfirm={async () => {
        if (!valid) return;
        await offset.mutateAsync({
          owner_id: debt.owner_id,
          product_id: debt.product_id,
          harvest_id: debt.harvest_id,
          from_harvest_id: source.harvest_id,
          quantity,
          expected_open_quantity: debt.open_quantity,
        });
        notify.success(offsetDoneText(debt, from, quantity));
      }}
      notice={
        <div className="flex flex-col gap-4">
          {debt.offset_sources.length > 1 ? (
            <Field>
              <FieldLabel htmlFor={`${id}-source`}>{OFFSET_TEXTS.source}</FieldLabel>
              <Select
                value={String(index)}
                onValueChange={(next) => {
                  const chosen = Number(next);
                  setIndex(chosen);
                  setQuantity(Math.min(debt.offset_sources[chosen].quantity, debt.open_quantity));
                }}
              >
                <SelectTrigger id={`${id}-source`}>
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  {debt.offset_sources.map((option, position) => (
                    <SelectItem key={option.harvest_id ?? ""} value={String(position)}>
                      {`${harvestName(option)} (${sacks(option.quantity)})`}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </Field>
          ) : null}
          <Field data-invalid={!valid || undefined}>
            <FieldLabel htmlFor={`${id}-quantity`}>{OFFSET_TEXTS.quantity}</FieldLabel>
            <QuantityInput
              id={`${id}-quantity`}
              value={quantity}
              onChange={setQuantity}
              unit="sc"
              aria-invalid={!valid || undefined}
              aria-describedby={`${id}-limit`}
            />
            <p id={`${id}-limit`} className="text-sm text-muted-foreground">
              {`Saldo em ${from}: ${sacks(source.quantity)}. No máximo ${sacks(most)}.`}
            </p>
          </Field>
        </div>
      }
    />
  );
}
