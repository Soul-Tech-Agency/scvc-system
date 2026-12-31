"use client";

import type { ReactNode } from "react";
import { useFormContext } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FormField } from "@/components/shared/form-field";
import { WarningNote } from "@/components/shared/warning-note";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useIsOwner } from "@/lib/account/active-company-context";
import { formatCalendarDate } from "@/lib/formatters";
import { todayInBrasilia } from "@/lib/period";
import { isCalendarDate } from "@/lib/validators";

import { useDefaultDue } from "../api/settings";
import {
  defaultDueSentence,
  keptDueSentence,
  spotDueSentence,
  typedDueSentence,
  type TitleWord,
} from "../lib/commercial";
import { FINANCE_PATHS } from "../lib/paths";
import { OtherTabLink } from "./purchase-above-balance";

export const DUE_DATE_TEXTS = {
  label: "Vencimento",
  reading: "Calculando o vencimento…",
  unread: "Não foi possível ver o prazo padrão. Sem uma data aqui, o vencimento é calculado ao salvar.",
  retry: "Tentar de novo",
  past: "Essa data já passou: a conta nasce vencida. Confira.",
  standard: "Usar o padrão",
  change: "Mudar o prazo padrão",
  define: "Definir um prazo padrão",
};

const TERMS_HREF = `${FINANCE_PATHS.settings}#prazos`;

export type DueDate = {
  date: string | null;
  standard: string | null;
  kept: string | null;
  hasTerm: boolean;
  changed: boolean;
  failed: boolean;
  sentence: string | null;
  past: boolean;
  spoken: string;
  readAgain: () => void;
};

export function useDueDate({
  word,
  date,
  typed = null,
  pricedLater = false,
  kept = null,
}: {
  word: TitleWord;
  date: string | null;
  typed?: string | null;
  pricedLater?: boolean;
  kept?: string | null;
}): DueDate {
  const today = todayInBrasilia();
  const fromToday = pricedLater && date !== null && date < today;
  const read = useDefaultDue(kept !== null ? null : fromToday ? today : date);
  const term = (word === "pagar" ? read.data?.purchase : read.data?.sale) ?? null;
  const standard = (date === null ? null : kept) ?? (read.data ? (term?.due_on ?? date) : null);
  const failed = read.isError && standard === null;
  const changed = typed !== null && typed !== standard;
  const valid = typed !== null && date !== null && isCalendarDate(typed) && typed >= date;
  const due = changed ? (valid ? typed : null) : standard;
  const past = due !== null && due < today;
  let sentence: string | null = null;
  if (changed) sentence = due === null ? null : typedDueSentence(due, standard, word, kept !== null);
  else if (standard !== null) {
    if (kept !== null) sentence = keptDueSentence(standard, word);
    else sentence = term ? defaultDueSentence(term, word, fromToday) : spotDueSentence(standard, word);
  } else if (date !== null) sentence = failed ? DUE_DATE_TEXTS.unread : DUE_DATE_TEXTS.reading;
  return {
    date: due,
    standard,
    kept,
    hasTerm: term !== null,
    changed,
    failed,
    sentence,
    past,
    spoken: [sentence === DUE_DATE_TEXTS.reading ? null : sentence, past ? DUE_DATE_TEXTS.past : null]
      .filter(Boolean)
      .join(" "),
    readAgain: () => void read.refetch(),
  };
}

export function DueDateField({ due }: { due: DueDate }) {
  const form = useFormContext<{ due?: string | null }>();
  const isOwner = useIsOwner();
  const hasSettings = useActiveCompany()?.company.kind === "grain_merchant";

  const act = (label: string, action: () => void) => (
    <Button
      type="button"
      variant="link"
      className="h-auto p-0 max-md:min-h-11"
      onClick={() => {
        action();
        form.setFocus("due");
      }}
    >
      {label}
    </Button>
  );

  let action: ReactNode = null;
  if (due.changed) {
    action = act(due.kept === null ? DUE_DATE_TEXTS.standard : `Voltar para ${formatCalendarDate(due.kept)}`, () => {
      form.setValue("due", null, { shouldDirty: true });
      form.clearErrors("due");
    });
  } else if (due.failed) {
    action = act(DUE_DATE_TEXTS.retry, due.readAgain);
  } else if (due.standard !== null && due.kept === null && isOwner && hasSettings) {
    action = <OtherTabLink href={TERMS_HREF}>{due.hasTerm ? DUE_DATE_TEXTS.change : DUE_DATE_TEXTS.define}</OtherTabLink>;
  }

  return (
    <div className="flex min-w-0 flex-col items-start gap-1">
      <FormField
        control={form.control}
        name="due"
        label={DUE_DATE_TEXTS.label}
        note={
          due.sentence ? (
            <span className="flex flex-col items-start gap-2">
              <span className="tabular-nums">{due.sentence}</span>{" "}
              {due.past ? <WarningNote>{DUE_DATE_TEXTS.past}</WarningNote> : null}
            </span>
          ) : undefined
        }
        render={({ field, controlProps }) => (
          <DateInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value ?? due.standard ?? ""}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="sm:max-w-60"
          />
        )}
      />
      {action}
    </div>
  );
}
