"use client";

import { useId } from "react";

import { MoneyInput } from "@/components/shared/money-input";
import { Checkbox } from "@/components/ui/checkbox";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import { useCommissions } from "../api/commissions";

export const PICKER_TEXTS = {
  legend: "Comissões pagas (opcional)",
  hint: "Sem marcar nenhuma, o pagamento vale para as mais antigas.",
};

/** The amount typed for each marked commission, by id. */
export type CommissionMarks = Record<string, number | null | undefined>;

export function markedPayments(marks: CommissionMarks) {
  return Object.entries(marks).flatMap(([commission_id, amount]) =>
    amount ? [{ commission_id, amount }] : [],
  );
}

export function CommissionPicker({
  brokerageId,
  marks,
  onChange,
}: {
  brokerageId: string;
  marks: CommissionMarks;
  onChange: (marks: CommissionMarks) => void;
}) {
  const id = useId();
  const list = useCommissions({ brokerage_id: brokerageId, per_page: 100 });
  const rows = (list.data?.data ?? []).filter((row) => (row.open_amount ?? 0) > 0).reverse();
  if (rows.length === 0) return null;

  return (
    <fieldset className="flex flex-col gap-1" aria-describedby={id}>
      <legend className="text-sm font-medium">{PICKER_TEXTS.legend}</legend>
      <p id={id} className="text-sm text-muted-foreground">
        {PICKER_TEXTS.hint}
      </p>
      {rows.map((row) => {
        const open = row.open_amount ?? 0;
        const name = `Comissão de ${formatCalendarDate(row.earned_on)} · falta ${formatMoney(open)}`;
        const checked = row.id in marks;
        return (
          <div key={row.id} className="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between">
            <label className="flex min-h-11 items-center gap-2 text-sm tabular-nums">
              <Checkbox
                checked={checked}
                onCheckedChange={(next) => {
                  const others = Object.fromEntries(Object.entries(marks).filter(([key]) => key !== row.id));
                  onChange(next === true ? { ...others, [row.id]: open } : others);
                }}
              />
              {name}
            </label>
            {checked ? (
              <MoneyInput
                aria-label={`Valor pago: ${name}`}
                className="sm:max-w-40"
                value={marks[row.id] ?? null}
                onChange={(next) => onChange({ ...marks, [row.id]: typeof next === "number" ? next : null })}
              />
            ) : null}
          </div>
        );
      })}
    </fieldset>
  );
}
