"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { Plus, X } from "lucide-react";
import { useId } from "react";
import { useFieldArray, useForm, useWatch } from "react-hook-form";

import { CANCEL_LABEL } from "@/components/shared/confirm-dialog";
import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { PercentInput } from "@/components/shared/percent-input";
import { RadioField } from "@/components/shared/radio-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { currentMonthInBrasilia } from "@/lib/month";
import { notify } from "@/lib/notify";
import { formatPercent, rateFromHundredths, rateHundredths } from "@/lib/percent";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useSetAllocation, type AllocationRow } from "../api/allocations";
import type { CostCenter } from "../api/cost-centers";
import { competenceDate, formatCompetence } from "../lib/competence";
import {
  allocationSchema,
  sumMessage,
  sumOf,
  type AllocationInput,
  type AllocationValues,
} from "../schemas/allocation-schema";

export const ALLOCATION_DIALOG_TEXTS = {
  title: (name: string) => `Rateio de ${name}`,
  scope: "Vale para",
  onlyMonth: (month: string) => `Só ${month}`,
  fromMonth: (month: string) => `Todos os meses a partir de ${month}`,
  fromMonthHelp: "Um mês com folha já registrada não muda: para ele, escolha só aquele mês.",
  sector: (line: number) => `Setor da linha ${line}`,
  percent: (line: number) => `Percentual da linha ${line}`,
  removeLine: (line: number) => `Remover a linha ${line}`,
  addLine: "Adicionar setor",
  sum: (percent: string) => `Soma ${percent}`,
  saved: "Rateio salvo.",
};

const API_ERRORS: ApiErrorOptions<AllocationInput> = {
  codes: { allocation_sum: "alert", allocation_changed: "alert", not_found: "alert" },
  fallback: "alert",
};

const EMPTY_LINE: AllocationInput["lines"][number] = { cost_center_id: "", percent: null };

function AllocationForm({
  row,
  name,
  competence,
  sectors,
  onClose,
}: {
  row: AllocationRow;
  name: string;
  competence: string;
  sectors: readonly CostCenter[];
  onClose: () => void;
}) {
  const set = useSetAllocation();
  const sumId = useId();
  const month = formatCompetence(competenceDate(competence));
  const known = row.lines.filter((line) => sectors.some((sector) => sector.id === line.cost_center_id));
  const form = useForm<AllocationInput, unknown, AllocationValues>({
    resolver: zodResolver(allocationSchema),
    mode: "onTouched",
    defaultValues: {
      scope: "month",
      lines: known.length
        ? known.map((line) => ({ cost_center_id: line.cost_center_id, percent: rateFromHundredths(line.share) }))
        : [EMPTY_LINE],
    },
  });
  const lines = useFieldArray({ control: form.control, name: "lines" });
  const sum = sumOf(useWatch({ control: form.control, name: "lines" }));
  const problem = sumMessage(sum);

  const onSubmit = async (values: AllocationValues) => {
    await set.mutateAsync({
      employeeId: row.employee_id,
      body: {
        scope: values.scope,
        valid_from: competenceDate(competence),
        expected_allocation_id: values.scope === "default" ? row.default_allocation_id : row.allocation_id,
        lines: values.lines.map((line) => ({
          cost_center_id: line.cost_center_id,
          share: rateHundredths(line.percent) ?? 0,
        })),
      },
    });
    notify.success(ALLOCATION_DIALOG_TEXTS.saved);
    onClose();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-5">
      {competence >= currentMonthInBrasilia() ? (
        <RadioField
          control={form.control}
          name="scope"
          legend={ALLOCATION_DIALOG_TEXTS.scope}
          options={[
            { value: "month", label: ALLOCATION_DIALOG_TEXTS.onlyMonth(month) },
            {
              value: "default",
              label: ALLOCATION_DIALOG_TEXTS.fromMonth(month),
              description: ALLOCATION_DIALOG_TEXTS.fromMonthHelp,
            },
          ]}
        />
      ) : (
        <p className="text-sm text-muted-foreground">
          {ALLOCATION_DIALOG_TEXTS.scope}: {ALLOCATION_DIALOG_TEXTS.onlyMonth(month)}
        </p>
      )}
      <ul aria-label={ALLOCATION_DIALOG_TEXTS.title(name)} className="flex flex-col gap-3">
        {lines.fields.map((line, index) => (
          <li key={line.id} className="flex items-start gap-2">
            <div className="min-w-0 flex-1">
              <FormField
                control={form.control}
                name={`lines.${index}.cost_center_id`}
                label={ALLOCATION_DIALOG_TEXTS.sector(index + 1)}
                hideLabel
                render={({ field, controlProps }) => (
                  <Select value={field.value} onValueChange={field.onChange}>
                    <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="w-full max-md:h-11">
                      <SelectValue placeholder="Escolha o setor" />
                    </SelectTrigger>
                    <SelectContent>
                      {sectors.map((sector) => (
                        <SelectItem key={sector.id} value={sector.id}>
                          {sector.name}
                        </SelectItem>
                      ))}
                    </SelectContent>
                  </Select>
                )}
              />
            </div>
            <div className="w-32">
              <FormField
                control={form.control}
                name={`lines.${index}.percent`}
                label={ALLOCATION_DIALOG_TEXTS.percent(index + 1)}
                hideLabel
                render={({ field, controlProps }) => (
                  <PercentInput
                    {...controlProps}
                    ref={field.ref}
                    name={field.name}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                  />
                )}
              />
            </div>
            <Button
              type="button"
              variant="ghost"
              size="icon"
              className="max-md:size-11"
              aria-label={ALLOCATION_DIALOG_TEXTS.removeLine(index + 1)}
              disabled={lines.fields.length === 1}
              onClick={() => lines.remove(index)}
            >
              <X aria-hidden="true" />
            </Button>
          </li>
        ))}
      </ul>
      <Button type="button" variant="outline" className="self-start" onClick={() => lines.append(EMPTY_LINE)}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        {ALLOCATION_DIALOG_TEXTS.addLine}
      </Button>
      <p id={sumId} role="status" className="text-sm">
        {problem ?? ALLOCATION_DIALOG_TEXTS.sum(formatPercent(rateFromHundredths(sum)))}
      </p>
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose}>
          {CANCEL_LABEL}
        </Button>
        <SubmitButton pendingLabel="Salvando…" disabled={problem !== null} aria-describedby={sumId}>
          Salvar
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function AllocationDialog({
  row,
  name,
  competence,
  sectors,
  onClose,
}: {
  row: AllocationRow | null;
  name: string;
  competence: string;
  sectors: readonly CostCenter[];
  onClose: () => void;
}) {
  const returnFocus = useReturnFocus();
  return (
    <Dialog open={row !== null} onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent
        className="max-h-svh overflow-y-auto sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        aria-describedby={undefined}
      >
        <DialogHeader>
          <DialogTitle>{ALLOCATION_DIALOG_TEXTS.title(name)}</DialogTitle>
        </DialogHeader>
        {row ? <AllocationForm row={row} name={name} competence={competence} sectors={sectors} onClose={onClose} /> : null}
      </DialogContent>
    </Dialog>
  );
}
