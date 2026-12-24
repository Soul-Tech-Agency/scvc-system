"use client";

import { Plus, Trash2 } from "lucide-react";
import { useEffect, useRef } from "react";
import { useFieldArray, useWatch, type Control, type UseFormReturn } from "react-hook-form";

import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { OptionCombobox } from "@/components/shared/option-combobox";
import { Button } from "@/components/ui/button";
import { FieldLegend, FieldSet } from "@/components/ui/field";
import { Input } from "@/components/ui/input";

import type { DraftEmployeeData, RubricNature } from "../api/types";
import { RUBRIC_NATURE_LABELS } from "../lib/labels";
import { emptyLine, totalsOf, type EmployeeInput } from "../lib/run-form";
import { JOB_TITLE_MAX, type RunFormInput, type RunFormValues } from "../schemas/run-schema";

export const RUN_EMPLOYEE_TEXTS = {
  removed: "Funcionário removido",
  removedNote: "Este funcionário foi removido do cadastro. As linhas dele continuam na folha e nos totais.",
  newEmployee: "Novo funcionário",
  remove: "Remover",
  removeEmployee: (name: string) => `Remover ${name} da folha`,
  addLine: "Adicionar rubrica",
  removeLine: (index: number) => `Remover a rubrica ${index}`,
  linesCaption: (name: string) => `Rubricas de ${name}`,
  basesLegend: "Bases do contador",
  summary: "Proventos {earnings} · Descontos {deductions} · Líquido {net}",
  employeeSearch: "Buscar funcionário",
  employeeEmpty: "Nenhum funcionário cadastrado.",
  rubricSearch: "Buscar rubrica por código ou descrição",
  rubricEmpty: "Nenhuma rubrica encontrada.",
};

export type RubricOption = { id: string; code: string; description: string; nature: RubricNature };

type FormControl = Control<RunFormInput, unknown, RunFormValues>;

function countText(noun: [string, string]) {
  return (count: number) => (count === 1 ? `1 ${noun[0]}` : `${count} ${noun[1]}`);
}

function EmployeeSummary({
  control,
  index,
  natureOf,
}: {
  control: FormControl;
  index: number;
  natureOf: (rubricId: string) => RubricNature | null;
}) {
  const lines = useWatch({ control, name: `employees.${index}.lines` });
  const totals = totalsOf(lines, natureOf);
  return (
    <p className="flex flex-wrap gap-x-2 text-sm tabular-nums">
      <span>
        Proventos <Money value={totals.earnings} />
      </span>
      <span aria-hidden="true">·</span>
      <span>
        Descontos <Money value={totals.deductions} />
      </span>
      <span aria-hidden="true">·</span>
      <span>
        Líquido <Money value={totals.net} />
      </span>
    </p>
  );
}

function Lines({
  form,
  index,
  name,
  rubrics,
  natureOf,
}: {
  form: UseFormReturn<RunFormInput, unknown, RunFormValues>;
  index: number;
  name: string;
  rubrics: readonly RubricOption[];
  natureOf: (rubricId: string) => RubricNature | null;
}) {
  const { fields, append, remove } = useFieldArray({ control: form.control, name: `employees.${index}.lines` });
  const lines = useWatch({ control: form.control, name: `employees.${index}.lines` });
  const addButton = useRef<HTMLButtonElement>(null);
  const focusLine = useRef<number | null>(null);
  const options = rubrics.map((rubric) => ({
    value: rubric.id,
    label: `${rubric.code} ${rubric.description}`,
    keywords: rubric.code,
  }));

  useEffect(() => {
    const target = focusLine.current;
    if (target === null) return;
    focusLine.current = null;
    if (target < 0) addButton.current?.focus();
    else form.setFocus(`employees.${index}.lines.${target}.rubric_id`);
  }, [fields.length, form, index]);

  return (
    <div className="flex flex-col gap-2">
      <h4 className="text-sm font-semibold">Rubricas</h4>
      <ul aria-label={RUN_EMPLOYEE_TEXTS.linesCaption(name)} className="flex flex-col gap-3">
        {fields.map((item, line) => {
          const rubricId = lines[line]?.rubric_id ?? null;
          const nature = rubricId ? natureOf(rubricId) : null;
          return (
            <li key={item.id} className="grid grid-cols-2 gap-2 md:grid-cols-[minmax(14rem,2fr)_8rem_10rem_6rem_auto] md:items-start">
              <div className="col-span-2 md:col-span-1">
                <FormField
                  control={form.control}
                  name={`employees.${index}.lines.${line}.rubric_id`}
                  label={`Rubrica ${line + 1}`}
                  render={({ field, controlProps }) => (
                    <OptionCombobox
                      {...controlProps}
                      ref={field.ref}
                      value={field.value}
                      onChange={field.onChange}
                      onBlur={field.onBlur}
                      options={options}
                      label={`Rubrica ${line + 1}`}
                      placeholder="Escolha a rubrica"
                      searchLabel={RUN_EMPLOYEE_TEXTS.rubricSearch}
                      emptyText={RUN_EMPLOYEE_TEXTS.rubricEmpty}
                      countText={countText(["rubrica", "rubricas"])}
                    />
                  )}
                />
              </div>
              <FormField
                control={form.control}
                name={`employees.${index}.lines.${line}.reference`}
                label={`Referência ${line + 1}`}
                optional
                render={({ field, controlProps }) => (
                  <NumberTextInput
                    {...controlProps}
                    {...field}
                    inputMode="decimal"
                    className="text-right tabular-nums"
                    sanitize={(text) => text.replace(/[^\d.,]/g, "")}
                    onChange={field.onChange}
                  />
                )}
              />
              <FormField
                control={form.control}
                name={`employees.${index}.lines.${line}.amount`}
                label={`Valor ${line + 1}`}
                render={({ field, controlProps }) => (
                  <MoneyInput
                    {...controlProps}
                    ref={field.ref}
                    value={field.value}
                    onChange={field.onChange}
                    onBlur={field.onBlur}
                    onKeyDown={(event) => {
                      if (event.key === "Enter" && !event.ctrlKey && line === fields.length - 1) {
                        event.preventDefault();
                        append(emptyLine(), { shouldFocus: false });
                        focusLine.current = line + 1;
                      }
                    }}
                  />
                )}
              />
              <p className="self-center text-sm text-muted-foreground md:pt-6">
                {nature ? RUBRIC_NATURE_LABELS[nature] : null}
              </p>
              <Button
                type="button"
                variant="ghost"
                size="icon"
                className="self-center max-md:size-11 md:mt-6"
                aria-label={RUN_EMPLOYEE_TEXTS.removeLine(line + 1)}
                onClick={() => {
                  remove(line);
                  focusLine.current = line > 0 ? line - 1 : -1;
                }}
              >
                <Trash2 aria-hidden="true" />
              </Button>
            </li>
          );
        })}
      </ul>
      <div>
        <Button
          ref={addButton}
          type="button"
          variant="outline"
          className="max-md:h-11"
          onClick={() => {
            append(emptyLine(), { shouldFocus: false });
            focusLine.current = fields.length;
          }}
        >
          <Plus aria-hidden="true" />
          {RUN_EMPLOYEE_TEXTS.addLine}
        </Button>
      </div>
    </div>
  );
}

export function RunEmployeeBlock({
  form,
  index,
  employee,
  candidates,
  rubrics,
  natureOf,
  onRemove,
}: {
  form: UseFormReturn<RunFormInput, unknown, RunFormValues>;
  index: number;
  employee: EmployeeInput;
  candidates: readonly DraftEmployeeData[];
  rubrics: readonly RubricOption[];
  natureOf: (rubricId: string) => RubricNature | null;
  onRemove: () => void;
}) {
  const name = employee.employee_purged
    ? RUN_EMPLOYEE_TEXTS.removed
    : (employee.employee_name ?? RUN_EMPLOYEE_TEXTS.newEmployee);
  const headingId = `run-employee-${index}`;
  const options = candidates.map((candidate) => ({
    value: candidate.employee_id,
    label: candidate.employee_name ?? RUN_EMPLOYEE_TEXTS.removed,
  }));

  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-4 rounded-lg border p-4">
      <div className="flex items-start justify-between gap-3">
        <div className="flex flex-col gap-1">
          <h3 id={headingId} className="font-semibold">
            {name}
          </h3>
          {employee.employee_purged ? (
            <p className="text-sm text-muted-foreground">{RUN_EMPLOYEE_TEXTS.removedNote}</p>
          ) : null}
        </div>
        <Button type="button" variant="ghost" className="max-md:h-11" aria-label={RUN_EMPLOYEE_TEXTS.removeEmployee(name)} onClick={onRemove}>
          <Trash2 aria-hidden="true" />
          {RUN_EMPLOYEE_TEXTS.remove}
        </Button>
      </div>
      <div className="grid gap-3 md:grid-cols-4">
        {employee.employee_purged ? (
          <div className="flex flex-col gap-1">
            <span className="text-sm font-medium">Funcionário</span>
            <span>{RUN_EMPLOYEE_TEXTS.removed}</span>
          </div>
        ) : (
          <FormField
            control={form.control}
            name={`employees.${index}.employee_id`}
            label="Funcionário"
            render={({ field, controlProps }) => (
              <OptionCombobox
                {...controlProps}
                ref={field.ref}
                value={field.value}
                onChange={(next) => {
                  field.onChange(next);
                  const chosen = candidates.find((candidate) => candidate.employee_id === next);
                  if (!chosen) return;
                  form.setValue(`employees.${index}.employee_name`, chosen.employee_name);
                  form.setValue(`employees.${index}.job_title`, chosen.job_title);
                  if (chosen.base_salary !== null) form.setValue(`employees.${index}.base_salary`, chosen.base_salary);
                }}
                onBlur={field.onBlur}
                options={options}
                selectedLabel={employee.employee_name}
                label="Funcionário"
                placeholder="Escolha o funcionário"
                searchLabel={RUN_EMPLOYEE_TEXTS.employeeSearch}
                emptyText={RUN_EMPLOYEE_TEXTS.employeeEmpty}
                countText={countText(["funcionário", "funcionários"])}
              />
            )}
          />
        )}
        {employee.job_title === null ? (
          <div className="flex flex-col gap-1">
            <span className="text-sm font-medium">Cargo</span>
            <span>
              <span aria-hidden="true">—</span>
              <span className="sr-only">não informado</span>
            </span>
          </div>
        ) : (
          <FormField
            control={form.control}
            name={`employees.${index}.job_title`}
            label="Cargo"
            render={({ field, controlProps }) => (
              <Input {...controlProps} {...field} value={field.value ?? ""} autoComplete="off" maxLength={JOB_TITLE_MAX} />
            )}
          />
        )}
        <FormField
          control={form.control}
          name={`employees.${index}.base_salary`}
          label="Salário base"
          render={({ field, controlProps }) => (
            <MoneyInput {...controlProps} ref={field.ref} value={field.value} onChange={field.onChange} onBlur={field.onBlur} />
          )}
        />
        <FormField
          control={form.control}
          name={`employees.${index}.monthly_hours`}
          label="Horas/mês"
          render={({ field, controlProps }) => (
            <NumberTextInput
              {...controlProps}
              {...field}
              inputMode="decimal"
              className="text-right tabular-nums"
              sanitize={(text) => text.replace(/[^\d.,]/g, "")}
              onChange={field.onChange}
            />
          )}
        />
      </div>
      <Lines form={form} index={index} name={name} rubrics={rubrics} natureOf={natureOf} />
      <FieldSet className="gap-3">
        <FieldLegend variant="label">{RUN_EMPLOYEE_TEXTS.basesLegend}</FieldLegend>
        <div className="grid grid-cols-2 gap-3 md:grid-cols-4">
          {(
            [
              ["inss_base", "Base INSS"],
              ["fgts_base", "Base FGTS"],
              ["fgts_amount", "Valor FGTS"],
              ["irrf_base", "Base IRRF"],
            ] as const
          ).map(([field, label]) => (
            <FormField
              key={field}
              control={form.control}
              name={`employees.${index}.${field}`}
              label={label}
              render={({ field: input, controlProps }) => (
                <MoneyInput {...controlProps} ref={input.ref} value={input.value} onChange={input.onChange} onBlur={input.onBlur} />
              )}
            />
          ))}
        </div>
      </FieldSet>
      <EmployeeSummary control={form.control} index={index} natureOf={natureOf} />
    </section>
  );
}
