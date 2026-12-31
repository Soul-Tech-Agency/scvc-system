"use client";

import { useId, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { QuantityInput } from "@/components/shared/quantity-input";
import { Field, FieldLabel } from "@/components/ui/field";
import type { NumberFieldValue } from "@/lib/form-schemas";
import { notify } from "@/lib/notify";

import { useRefreshGrainDebts, useWaiveGrainDebt, type GrainDebt } from "../api/grain-debts";
import { debtLine, debtUnit, waiveLimitText, waiveTexts, waivedDoneText } from "../lib/grain-debts";

const ERROR_CODES = [
  "grain_debt_changed",
  "grain_debt_not_found",
  "grain_debt_exceeded",
  "insufficient_stock",
  "period_closed",
  "forbidden",
];

export function GrainDebtWaiveDialog({ debt, onClose }: { debt: GrainDebt; onClose: () => void }) {
  const waive = useWaiveGrainDebt();
  const refresh = useRefreshGrainDebts();
  const id = useId();
  const texts = waiveTexts(debt);
  const [quantity, setQuantity] = useState<NumberFieldValue>(debt.open_quantity);
  const valid = typeof quantity === "number" && quantity > 0 && quantity <= debt.open_quantity;

  return (
    <ConfirmDialog
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
      title={texts.action}
      description={`${debtLine(debt)}. ${texts.explain}`}
      confirmLabel={texts.action}
      pendingLabel={texts.pending}
      confirmDisabled={!valid}
      reason={{ label: texts.reason, required: texts.reasonRequired }}
      codes={ERROR_CODES}
      onError={() => void refresh()}
      onConfirm={async (reason) => {
        if (!valid) return;
        const ownStockLeft = await waive.mutateAsync({
          owner_id: debt.owner_id,
          product_id: debt.product_id,
          harvest_id: debt.harvest_id,
          quantity,
          reason,
          expected_open_quantity: debt.open_quantity,
        });
        notify.success(waivedDoneText(debt, quantity, ownStockLeft));
      }}
      notice={
        <Field data-invalid={!valid || undefined}>
          <FieldLabel htmlFor={`${id}-quantity`}>{texts.quantity}</FieldLabel>
          <QuantityInput
            id={`${id}-quantity`}
            value={quantity}
            onChange={setQuantity}
            unit={debtUnit(debt) ?? "un"}
            aria-invalid={!valid || undefined}
            aria-describedby={`${id}-limit`}
          />
          <p id={`${id}-limit`} className="text-sm text-muted-foreground">
            {waiveLimitText(debt)}
          </p>
        </Field>
      }
    />
  );
}
