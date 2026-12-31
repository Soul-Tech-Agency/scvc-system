"use client";

import type { ReactNode } from "react";
import { useFormContext } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { DUE_DATE_TEXTS, type DueDate } from "@/components/shared/due-date";
import { FormField } from "@/components/shared/form-field";
import { WarningNote } from "@/components/shared/warning-note";
import { Button } from "@/components/ui/button";
import { useActiveCompany, useIsOwner } from "@/lib/account/active-company-context";
import { formatCalendarDate } from "@/lib/formatters";

import { FINANCE_PATHS } from "../lib/paths";
import { OtherTabLink } from "./purchase-above-balance";

export { DUE_DATE_TEXTS, useDueDate, type DueDate } from "@/components/shared/due-date";

const TERMS_HREF = `${FINANCE_PATHS.settings}#prazos`;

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
