"use client";

import { useId } from "react";
import { useFormContext, useFormState, useWatch } from "react-hook-form";

import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { InputGroup, InputGroupAddon, InputGroupText } from "@/components/ui/input-group";
import { formatQuantity } from "@/lib/units";

import { MANUAL_DISCOUNTS, manualDiscountLines, type ManualDiscountsInput } from "../lib/manual-discounts";
import { manualDiscountPercentages } from "../schemas/correction-schema";

export const MANUAL_DISCOUNTS_HELP = "Digite o percentual de cada desconto. O sistema calcula os quilos sobre o peso líquido.";

type DiscountsForm = { manual_discounts: ManualDiscountsInput };

export function ManualDiscountFields({ netGrams }: { netGrams: number | null }) {
  const { control } = useFormContext<DiscountsForm>();
  const typed = useWatch({ control, name: "manual_discounts" });
  const { errors } = useFormState({ control, name: "manual_discounts" });
  const message = errors.manual_discounts?.message;
  const helpId = useId();
  const errorId = useId();
  const percentages = manualDiscountPercentages(typed);
  const lines = netGrams !== null && percentages && !message ? manualDiscountLines(netGrams, percentages) : [];
  const total = lines.reduce((sum, line) => sum + line.grams, 0);
  return (
    <FieldSet
      data-invalid={message ? true : undefined}
      aria-describedby={message ? `${helpId} ${errorId}` : helpId}
      className="min-w-0 gap-3"
    >
      <FieldLegend variant="label">
        Descontos <span className="font-normal text-muted-foreground">(opcional)</span>
      </FieldLegend>
      <p id={helpId} className="text-sm text-muted-foreground">
        {MANUAL_DISCOUNTS_HELP}
      </p>
      <div className="grid items-start gap-4 sm:grid-cols-2 md:grid-cols-3">
        {MANUAL_DISCOUNTS.map(({ kind, label }) => {
          const line = lines.find((each) => each.kind === kind);
          return (
            <FormField
              key={kind}
              control={control}
              name={`manual_discounts.${kind}`}
              label={label}
              description={line ? formatQuantity(line.grams, "kg") : undefined}
              render={({ field, controlProps }) => (
                <InputGroup className="max-md:h-11">
                  <NumberTextInput
                    grouped
                    {...controlProps}
                    {...field}
                    aria-required={undefined}
                    sanitize={(text) => text}
                    inputMode="decimal"
                    className="tabular-nums max-md:text-base"
                  />
                  <InputGroupAddon align="inline-end">
                    <InputGroupText>%</InputGroupText>
                  </InputGroupAddon>
                </InputGroup>
              )}
            />
          );
        })}
      </div>
      {netGrams !== null && lines.length > 0 ? (
        <p className="text-sm tabular-nums">
          {`Total dos descontos: ${formatQuantity(total, "kg")} · Peso final ${formatQuantity(netGrams - total, "kg")}`}
        </p>
      ) : null}
      {message ? <FieldErrorMessage id={errorId} message={message} /> : null}
    </FieldSet>
  );
}
