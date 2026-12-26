"use client";

import { CircleAlert, CircleCheck, Plus } from "lucide-react";
import {
  useEffect,
  useId,
  useRef,
  useState,
  type FocusEvent,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import { useFieldArray, useFormContext, useFormState, useWatch } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { FieldErrorMessage, FormField } from "@/components/shared/form-field";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { Button } from "@/components/ui/button";
import { Field, FieldLabel, FieldLegend, FieldSet } from "@/components/ui/field";
import {
  InputGroup,
  InputGroupAddon,
  InputGroupText,
} from "@/components/ui/input-group";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { DATE_MESSAGES } from "@/lib/form-schemas";
import { formatMoney } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";
import { isCalendarDate } from "@/lib/validators";

import {
  DEFAULT_INTERVAL_DAYS,
  MAX_INSTALLMENTS,
  amountOf,
  divideInstallments,
  dueDateOrder,
  installmentsSum,
  nextInstallment,
  sumState,
  type InstallmentInput,
  type SumState,
} from "../lib/installments";
import { rowBlur } from "../lib/row-blur";
import { useFocusOnSubmit } from "../lib/use-focus-on-submit";
import { usePoliteText } from "../lib/use-polite-text";
import { INSTALLMENT_MESSAGES } from "../schemas/installments-schema";

export const INSTALLMENTS_TEXTS = {
  legend: "Parcelas",
  count: "Dividir em",
  countUnit: "parcelas",
  interval: "A cada",
  intervalUnit: "dias",
  first: "A partir de",
  divide: "Dividir",
  add: "Adicionar parcela",
  number: "Nº",
  due: "Vencimento",
  amount: "Valor",
  remove: "Remover",
  actions: "Ações",
  caption: "Parcelas",
  countError: `Use de 1 a ${MAX_INSTALLMENTS} parcelas.`,
  intervalError: "Informe o intervalo em dias.",
};

export function sumLineText(state: SumState, sum: number, expected: number | null): string {
  switch (state.kind) {
    case "match":
    case "open":
      return expected === null
        ? `Soma das parcelas: ${formatMoney(sum)}`
        : `Soma das parcelas: ${formatMoney(sum)} de ${formatMoney(expected)}`;
    case "missing":
      return `Faltam ${formatMoney(state.difference)} para fechar o valor.`;
    case "over":
      return `Passam ${formatMoney(state.difference)} do valor.`;
  }
}

type InstallmentsHost = { installments: InstallmentInput[] };

type GeneratorErrors = { count?: string; interval?: string; first?: string };

function wholeNumber(text: string): number | null {
  return /^\d+$/.test(text.trim()) ? Number(text.trim()) : null;
}

function Generator({
  defaultDueOn,
  rows,
  onDivide,
}: {
  defaultDueOn: string;
  rows: number;
  onDivide: (count: number, interval: number, first: string) => void;
}) {
  const id = useId();
  const [count, setCount] = useState(String(rows));
  const [interval, setInterval] = useState(String(DEFAULT_INTERVAL_DAYS));
  const [first, setFirst] = useState(defaultDueOn);
  const [errors, setErrors] = useState<GeneratorErrors>({});

  const divide = () => {
    const parsedCount = wholeNumber(count);
    const parsedInterval = wholeNumber(interval);
    const next: GeneratorErrors = {};
    if (parsedCount === null || parsedCount < 1 || parsedCount > MAX_INSTALLMENTS) {
      next.count = INSTALLMENTS_TEXTS.countError;
    }
    if (parsedInterval === null || parsedInterval < 1) next.interval = INSTALLMENTS_TEXTS.intervalError;
    if (first.trim() === "") next.first = DATE_MESSAGES.required;
    else if (!isCalendarDate(first)) next.first = DATE_MESSAGES.invalid;
    setErrors(next);
    if (next.count || next.interval || next.first || parsedCount === null || parsedInterval === null) return;
    onDivide(parsedCount, parsedInterval, first);
  };

  const divideOnEnter = (event: KeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "Enter") return;
    const target = event.target;
    if (!(target instanceof HTMLInputElement) || !event.currentTarget.contains(target)) return;
    event.preventDefault();
    divide();
  };

  const field = (
    key: keyof GeneratorErrors,
    label: string,
    control: (props: { id: string; "aria-invalid"?: true; "aria-describedby"?: string }) => ReactNode,
  ) => {
    const controlId = `${id}-${key}`;
    const errorId = `${controlId}-error`;
    const message = errors[key];
    return (
      <Field data-invalid={message ? true : undefined} className="md:w-auto">
        <FieldLabel htmlFor={controlId}>{label}</FieldLabel>
        {control({
          id: controlId,
          ...(message ? { "aria-invalid": true as const, "aria-describedby": errorId } : {}),
        })}
        {message ? <FieldErrorMessage id={errorId} message={message} /> : null}
      </Field>
    );
  };

  return (
    <div className="flex flex-col gap-3 md:flex-row md:items-start" onKeyDown={divideOnEnter}>
      {field("count", INSTALLMENTS_TEXTS.count, (props) => (
        <InputGroup className="md:w-40">
          <NumberTextInput
            {...props}
            inputMode="numeric"
            value={count}
            sanitize={(text) => text.replace(/\D/g, "")}
            onChange={setCount}
            className="max-md:h-11"
            grouped
          />
          <InputGroupAddon align="inline-end">
            <InputGroupText>{INSTALLMENTS_TEXTS.countUnit}</InputGroupText>
          </InputGroupAddon>
        </InputGroup>
      ))}
      {field("interval", INSTALLMENTS_TEXTS.interval, (props) => (
        <InputGroup className="md:w-32">
          <NumberTextInput
            {...props}
            inputMode="numeric"
            value={interval}
            sanitize={(text) => text.replace(/\D/g, "")}
            onChange={setInterval}
            className="max-md:h-11"
            grouped
          />
          <InputGroupAddon align="inline-end">
            <InputGroupText>{INSTALLMENTS_TEXTS.intervalUnit}</InputGroupText>
          </InputGroupAddon>
        </InputGroup>
      ))}
      {field("first", INSTALLMENTS_TEXTS.first, (props) => (
        <DateInput {...props} value={first} onChange={setFirst} className="md:w-44" />
      ))}
      <Button
        type="button"
        variant="outline"
        onClick={divide}
        className="max-md:h-11 max-md:w-full md:mt-8"
      >
        {INSTALLMENTS_TEXTS.divide}
      </Button>
    </div>
  );
}

function SumLine({
  sum,
  expected,
  invalidMessage,
  lineRef,
}: {
  sum: number;
  expected: number | null;
  invalidMessage: string | null;
  lineRef: (element: HTMLDivElement | null) => void;
}) {
  const errorId = useId();
  const state = sumState(sum, expected);
  const text = sumLineText(state, sum, expected);
  const polite = usePoliteText(text);
  const wrong = state.kind === "missing" || state.kind === "over";
  return (
    <div className="flex flex-col gap-1">
      <div
        ref={lineRef}
        tabIndex={-1}
        data-invalid={invalidMessage ? "true" : undefined}
        aria-describedby={invalidMessage ? errorId : undefined}
        className={cn(
          "flex items-start gap-1.5 rounded-sm text-sm tabular-nums focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background",
          wrong && "text-destructive",
        )}
      >
        {state.kind === "match" ? (
          <CircleCheck aria-hidden="true" className="mt-0.5 size-4 shrink-0 text-success" />
        ) : wrong ? (
          <CircleAlert aria-hidden="true" className="mt-0.5 size-4 shrink-0" />
        ) : null}
        <span>{text}</span>
      </div>
      <p role="status" className="sr-only">
        {polite}
      </p>
      {invalidMessage ? <FieldErrorMessage id={errorId} message={invalidMessage} /> : null}
    </div>
  );
}

export type InstallmentsFieldProps = {
  expectedTotal: number | null;
  defaultDueOn: string;
  initialAutomatic?: boolean;
  legend?: string;
  showMismatch?: boolean;
};

export function InstallmentsField({
  expectedTotal,
  defaultDueOn,
  initialAutomatic = true,
  legend = INSTALLMENTS_TEXTS.legend,
  showMismatch = false,
}: InstallmentsFieldProps) {
  const form = useFormContext<InstallmentsHost>();
  const { control, getValues, setValue, setFocus } = form;
  const { fields, append, remove, move, replace } = useFieldArray({ control, name: "installments" });
  const rows = useWatch({ control, name: "installments" });
  const { submitCount, errors } = useFormState({ control });
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const [automatic, setAutomatic] = useState(initialAutomatic);
  const [generatorKey, setGeneratorKey] = useState(0);
  const sumElement = useRef<HTMLDivElement | null>(null);
  const sum = installmentsSum(rows ?? []);
  const state = sumState(sum, expectedTotal);
  const wrongSum = state.kind === "missing" || state.kind === "over";
  const apiMessage = errors.root?.installments?.message ?? null;
  const invalidMessage =
    apiMessage ?? ((showMismatch || submitCount > 0) && wrongSum && expectedTotal !== null ? INSTALLMENT_MESSAGES.sum(expectedTotal) : null);

  useEffect(() => {
    if (!automatic) return;
    const current = getValues("installments");
    const only = current.length === 1 ? current[0] : null;
    if (only && only.due_on === defaultDueOn && amountOf(only.amount) === expectedTotal) return;
    if (only) {
      setValue("installments.0.due_on", defaultDueOn);
      setValue("installments.0.amount", expectedTotal);
      return;
    }
    replace([{ due_on: defaultDueOn, amount: expectedTotal }]);
  }, [automatic, defaultDueOn, expectedTotal, getValues, setValue, replace]);

  useFocusOnSubmit(sumElement, invalidMessage !== null, submitCount);

  const touched = () => {
    if (automatic) setAutomatic(false);
  };

  const sortRows = () => {
    const order = dueDateOrder(getValues("installments"));
    if (!order) return;
    const positions = order.map((_, index) => index);
    for (let target = 0; target < positions.length; target += 1) {
      const from = positions.indexOf(order[target], target);
      if (from === target) continue;
      move(from, target);
      const [moved] = positions.splice(from, 1);
      positions.splice(target, 0, moved);
    }
  };

  const leaveDue = (event: FocusEvent<HTMLDivElement>) => {
    const next = event.relatedTarget;
    if (next instanceof Node && event.currentTarget.contains(next)) return;
    sortRows();
  };

  const divide = (count: number, interval: number, first: string) => {
    setAutomatic(false);
    replace(divideInstallments({ total: expectedTotal, count, intervalDays: interval, firstDueOn: first }));
    window.setTimeout(() => setFocus("installments.0.due_on"), 0);
  };

  const add = () => {
    setAutomatic(false);
    append(nextInstallment(getValues("installments"), expectedTotal, defaultDueOn), {
      focusName: `installments.${fields.length}.due_on`,
    });
  };

  const removeRow = (index: number) => {
    setAutomatic(false);
    remove(index);
    const target = Math.min(index, fields.length - 2);
    window.setTimeout(() => setFocus(`installments.${Math.max(target, 0)}.due_on`), 0);
  };

  const dueField = (index: number, hideLabel: boolean) => (
    <div onBlur={leaveDue}>
      <FormField
        control={control}
        name={`installments.${index}.due_on`}
        hideLabel={hideLabel}
        label={
          <>
            {INSTALLMENTS_TEXTS.due}{" "}
            <span className="sr-only">{`da parcela ${index + 1}`}</span>
          </>
        }
        render={({ field, controlProps }) => (
          <DateInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={(next) => {
              touched();
              field.onChange(next);
            }}
            onBlur={rowBlur(field.onBlur, () => index < getValues("installments").length)}
            className="md:w-44"
          />
        )}
      />
    </div>
  );

  const amountField = (index: number, hideLabel: boolean) => (
    <FormField
      control={control}
      name={`installments.${index}.amount`}
      hideLabel={hideLabel}
      label={
        <>
          {INSTALLMENTS_TEXTS.amount}{" "}
          <span className="sr-only">{`da parcela ${index + 1}`}</span>
        </>
      }
      render={({ field, controlProps }) => (
        <MoneyInput
          {...controlProps}
          ref={field.ref}
          name={field.name}
          value={field.value}
          onChange={(next) => {
            touched();
            field.onChange(next);
          }}
          onBlur={rowBlur(field.onBlur, () => index < getValues("installments").length)}
          className="md:w-48"
        />
      )}
    />
  );

  const removeButton = (index: number) =>
    fields.length > 1 ? (
      <Button
        type="button"
        variant="ghost"
        size="sm"
        aria-label={`Remover a parcela ${index + 1}`}
        onClick={() => removeRow(index)}
        className="max-md:h-11 max-md:w-full"
      >
        {INSTALLMENTS_TEXTS.remove}
      </Button>
    ) : null;

  return (
    <FieldSet className="min-w-0 gap-3">
      <FieldLegend variant="label" className="mb-0">
        {legend}
      </FieldLegend>
      <Generator
        key={generatorKey}
        defaultDueOn={defaultDueOn}
        rows={fields.length}
        onDivide={(count, interval, first) => {
          divide(count, interval, first);
          setGeneratorKey((value) => value + 1);
        }}
      />
      {isDesktop ? (
        <div className="rounded-lg border">
          <Table>
            <caption className="sr-only">{INSTALLMENTS_TEXTS.caption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="w-12 rounded-tl-lg bg-muted px-3">
                  {INSTALLMENTS_TEXTS.number}
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3">
                  {INSTALLMENTS_TEXTS.due}
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3">
                  {INSTALLMENTS_TEXTS.amount}
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3">
                  <span className="sr-only">{INSTALLMENTS_TEXTS.actions}</span>
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {fields.map((row, index) => (
                <TableRow key={row.id} className="hover:bg-transparent">
                  <TableHead scope="row" className="px-3 align-top pt-4 font-normal tabular-nums">
                    {index + 1}
                  </TableHead>
                  <TableCell className="px-3 py-2 align-top whitespace-normal">{dueField(index, true)}</TableCell>
                  <TableCell className="px-3 py-2 align-top whitespace-normal">{amountField(index, true)}</TableCell>
                  <TableCell className="px-3 py-2 text-right align-top">{removeButton(index)}</TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label={INSTALLMENTS_TEXTS.caption} className="flex flex-col gap-3">
          {fields.map((row, index) => (
            <li key={row.id} className="flex flex-col gap-3 rounded-lg border p-3">
              <p className="text-sm font-medium">{`Parcela ${index + 1}`}</p>
              {dueField(index, false)}
              {amountField(index, false)}
              {removeButton(index)}
            </li>
          ))}
        </ul>
      )}
      <div>
        <Button type="button" variant="outline" onClick={add} className="max-md:h-11 max-md:w-full">
          <Plus aria-hidden="true" data-icon="inline-start" />
          {INSTALLMENTS_TEXTS.add}
        </Button>
      </div>
      <SumLine
        sum={sum}
        expected={expectedTotal}
        invalidMessage={invalidMessage}
        lineRef={(element) => {
          sumElement.current = element;
        }}
      />
    </FieldSet>
  );
}

export function InstallmentsTable({
  installments,
  caption = INSTALLMENTS_TEXTS.caption,
}: {
  installments: readonly { number?: number; due_on: string; amount: number }[];
  caption?: string;
}) {
  return (
    <div className="rounded-lg border">
      <Table>
        <caption className="sr-only">{caption}</caption>
        <TableHeader>
          <TableRow className="hover:bg-transparent">
            <TableHead scope="col" className="w-12 rounded-tl-lg bg-muted px-3 text-right">
              {INSTALLMENTS_TEXTS.number}
            </TableHead>
            <TableHead scope="col" className="bg-muted px-3 text-right">
              {INSTALLMENTS_TEXTS.due}
            </TableHead>
            <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right">
              {INSTALLMENTS_TEXTS.amount}
            </TableHead>
          </TableRow>
        </TableHeader>
        <TableBody>
          {installments.map((row, index) => (
            <TableRow key={row.number ?? index} className="h-10 hover:bg-transparent">
              <TableCell className="px-3 text-right tabular-nums">{row.number ?? index + 1}</TableCell>
              <TableCell className="px-3 text-right">
                <DateTime value={row.due_on} format="date" />
              </TableCell>
              <TableCell className="px-3 text-right">
                <Money value={row.amount} />
              </TableCell>
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </div>
  );
}
