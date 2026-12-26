"use client";

import { Plus } from "lucide-react";
import { useState } from "react";
import { useWatch, type Control, type UseFieldArrayReturn } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { MonthInput } from "@/components/shared/month-input";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";

import { CARD_PREVIEW_TEXTS as TEXTS, informedText, startingDebtText } from "../lib/card-preview-texts";
import { CARD_TEXTS } from "../lib/card-texts";
import type { CardPreviewInput, CardPreviewValues } from "../schemas/card-preview-schema";
import { MAX_OPENING_BILLS } from "../schemas/card-schema";
import { AccountSelect } from "./account-select";

type CardPreviewControl = Control<CardPreviewInput, unknown, CardPreviewValues>;
export type OpeningRows = UseFieldArrayReturn<CardPreviewInput, "opening">;

export const EMPTY_OPENING: CardPreviewInput["opening"][number] = { month: "", amount: null };

const DAYS = [
  { name: "closing_day", label: TEXTS.closingDay },
  { name: "due_day", label: TEXTS.dueDay },
] as const;

export function CardPreviewFields({ control, companyId }: { control: CardPreviewControl; companyId: string | undefined }) {
  return (
    <>
      <FormField
        control={control}
        name="bank_account_id"
        label={CARD_TEXTS.billAccount}
        render={({ field, controlProps }) => (
          <AccountSelect
            {...controlProps}
            ref={field.ref}
            kind="bank"
            companyId={companyId}
            value={field.value}
            onChange={(next) => field.onChange(next)}
            onBlur={field.onBlur}
          />
        )}
      />
      <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
        <FormField
          control={control}
          name="brand"
          label={CARD_TEXTS.brand}
          render={({ field, controlProps }) => (
            <Input {...controlProps} {...field} autoComplete="off" maxLength={200} />
          )}
        />
        <FormField
          control={control}
          name="last_digits"
          label={CARD_TEXTS.lastDigits}
          description={CARD_TEXTS.numberHelp}
          render={({ field, controlProps }) => (
            <Input
              {...controlProps}
              {...field}
              inputMode="numeric"
              autoComplete="off"
              className="tabular-nums md:max-w-32"
            />
          )}
        />
        {DAYS.map(({ name, label }) => (
          <FormField
            key={name}
            control={control}
            name={name}
            label={label}
            render={({ field, controlProps }) => (
              <NumberTextInput
                {...controlProps}
                {...field}
                inputMode="numeric"
                sanitize={(text) => text.replace(/\D/g, "").slice(0, 2)}
                className="tabular-nums md:max-w-32"
              />
            )}
          />
        ))}
      </div>
    </>
  );
}

export function StartingDebtFields({
  control,
  rows,
  startsOn,
  debt,
}: {
  control: CardPreviewControl;
  rows: OpeningRows;
  startsOn: string;
  debt: number;
}) {
  const opening = useWatch({ control, name: "opening" });
  const informed = opening.reduce((sum, { amount }) => sum + (typeof amount === "number" ? amount : 0), 0);
  const text = informedText(debt, informed);
  const [said, setSaid] = useState(text);
  return (
    <FieldSet className="min-w-0 gap-3" onBlur={() => setSaid(text)}>
      <FieldLegend variant="label" className="mb-0">
        {startingDebtText(startsOn, debt)}
      </FieldLegend>
      {rows.fields.map((row, index) => (
        <div
          key={row.id}
          role="group"
          aria-label={`Fatura ${index + 1}`}
          className="flex flex-col gap-3 rounded-lg border p-3 md:flex-row md:items-start"
        >
          <FormField
            control={control}
            name={`opening.${index}.month`}
            label={TEXTS.openingMonth}
            className="md:w-56"
            render={({ field, controlProps }) => (
              <MonthInput {...controlProps} {...field} sheetTitle={TEXTS.openingMonth} />
            )}
          />
          <FormField
            control={control}
            name={`opening.${index}.amount`}
            label={TEXTS.openingAmount}
            className="md:flex-1"
            render={({ field, controlProps }) => <MoneyInput {...controlProps} {...field} className="md:w-48" />}
          />
          <Button
            type="button"
            variant="ghost"
            aria-label={`Remover a fatura ${index + 1}`}
            className="max-md:h-11 max-md:w-full md:mt-8"
            onClick={() => rows.remove(index)}
          >
            {CARD_TEXTS.removeOpening}
          </Button>
        </div>
      ))}
      <p aria-hidden="true" className="text-sm font-medium tabular-nums">
        {text}
      </p>
      <p role="status" className="sr-only">
        {said}
      </p>
      {rows.fields.length < MAX_OPENING_BILLS ? (
        <div>
          <Button
            type="button"
            variant="outline"
            className="max-md:h-11 max-md:w-full"
            onClick={() => rows.append(EMPTY_OPENING, { focusName: `opening.${rows.fields.length}.month` })}
          >
            <Plus aria-hidden="true" data-icon="inline-start" />
            {CARD_TEXTS.addOpening}
          </Button>
        </div>
      ) : null}
    </FieldSet>
  );
}
