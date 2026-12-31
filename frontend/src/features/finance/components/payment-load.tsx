"use client";

import { useId, useState } from "react";

import { ChoiceOption } from "@/components/shared/radio-field";
import { FieldDescription, FieldLegend, FieldSet } from "@/components/ui/field";
import { RadioGroup } from "@/components/ui/radio-group";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { formatQuantity } from "@/lib/units";

import type { PaymentLoad } from "../api/titles";

export const PAYMENT_LOAD_TEXTS = {
  legend: "De qual carga é este valor?",
  helper: "Mais de uma carga está nesta conta, e uma delas foi desfeita. Escolha uma para continuar.",
  undone: "Saída desfeita. Ela sai do contrato quando o valor dela não estiver mais pago.",
  standing: "Carga entregue. Continua no contrato.",
} as const;

export function paymentLoadLabel(load: PaymentLoad): string {
  return `Carga de ${formatCalendarDate(load.sold_on)}, ${formatQuantity(load.quantity, "sc")}, ${formatMoney(load.value)}`;
}

export function usePaymentLoad(loads: readonly PaymentLoad[] | undefined) {
  const [picked, setPicked] = useState("");
  const id = useId();
  const options = loads ?? [];
  const chosen = options.find((load) => load.sale_id === picked);
  return {
    body: chosen ? { load_sale_id: chosen.sale_id } : {},
    missing: options.length > 0 && !chosen,
    reset: () => setPicked(""),
    field:
      options.length > 0 ? (
        <FieldSet className="gap-3">
          <FieldLegend id={`${id}-legend`} variant="label">
            {PAYMENT_LOAD_TEXTS.legend}
          </FieldLegend>
          <FieldDescription id={`${id}-helper`}>{PAYMENT_LOAD_TEXTS.helper}</FieldDescription>
          <RadioGroup
            aria-labelledby={`${id}-legend`}
            aria-describedby={`${id}-helper`}
            aria-required
            value={chosen?.sale_id ?? ""}
            onValueChange={setPicked}
          >
            {options.map((load) => (
              <ChoiceOption
                key={load.sale_id}
                option={{
                  value: load.sale_id,
                  label: paymentLoadLabel(load),
                  description: load.undone ? PAYMENT_LOAD_TEXTS.undone : PAYMENT_LOAD_TEXTS.standing,
                }}
              />
            ))}
          </RadioGroup>
        </FieldSet>
      ) : null,
  };
}
