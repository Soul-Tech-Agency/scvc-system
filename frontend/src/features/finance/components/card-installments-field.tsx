"use client";

import type { Control, FieldPath, FieldValues } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Input } from "@/components/ui/input";
import { isCalendarDate } from "@/lib/validators";

import type { Card } from "../api/cards";
import { CARD_TEXTS } from "../lib/card-texts";
import { cardInstallmentsOf } from "../schemas/settlement-schema";
import { CardPurchasePreview } from "./card-purchase-preview";

export function CardInstallmentsField<
  TFieldValues extends FieldValues,
  TName extends FieldPath<TFieldValues>,
  TTransformed = TFieldValues,
>({
  control,
  name,
  card,
  installments,
  amount,
  date,
}: {
  control: Control<TFieldValues, unknown, TTransformed>;
  name: TName;
  card: Card | null;
  installments: string | undefined;
  amount: number;
  date: string;
}) {
  if (!card?.credit) return null;
  const count = cardInstallmentsOf(installments);
  return (
    <>
      <FormField
        control={control}
        name={name}
        label={CARD_TEXTS.installments}
        render={({ field, controlProps }) => (
          <Input
            {...controlProps}
            {...field}
            value={field.value ?? ""}
            inputMode="numeric"
            autoComplete="off"
            className="tabular-nums sm:max-w-32"
          />
        )}
      />
      {count !== null && isCalendarDate(date) && amount > 0 ? (
        <CardPurchasePreview
          cardId={card.id}
          available={card.credit.available}
          amount={amount}
          settledOn={date}
          installments={count}
          companyId={undefined}
        />
      ) : null}
    </>
  );
}
