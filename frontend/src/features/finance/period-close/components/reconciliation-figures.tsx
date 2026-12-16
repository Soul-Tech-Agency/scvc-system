"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { CheckCircle2, TriangleAlert } from "lucide-react";
import { useState, type ReactNode } from "react";
import { useForm } from "react-hook-form";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { MoneyInput } from "@/components/shared/money-input";
import { SubmitButton } from "@/components/shared/submit-button";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { isApiError } from "@/lib/api/api-error";
import type { ApiErrorOptions } from "@/lib/form-errors";
import type { NumberFieldValue } from "@/lib/form-schemas";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useSetStatementBalance } from "../api/period-close";
import type { Reconciliation } from "../api/types";
import { RECONCILIATION_TEXTS } from "../lib/texts";
import {
  statementBalanceSchema,
  type StatementBalanceInput,
  type StatementBalanceValues,
} from "../schemas/period-close-schemas";
import { Signed } from "./reconciliation-lists";

const BALANCE_ERRORS: ApiErrorOptions<StatementBalanceInput> = {
  codes: { period_closed: "none" },
};

function Figure({ label, children, className }: { label: string; children: ReactNode; className?: string }) {
  return (
    <div className={className ?? "flex flex-col gap-1 rounded-lg border p-4"}>
      <span className="text-sm text-muted-foreground">{label}</span>
      {children}
    </div>
  );
}

function DisplayValue({ value }: { value: number | null }) {
  return <Signed value={value} className="text-right text-2xl font-semibold" />;
}

export function DifferenceFigure({ value }: { value: number | null }) {
  return (
    <Figure label={RECONCILIATION_TEXTS.difference}>
      <DisplayValue value={value} />
      {value === null ? null : value === 0 ? (
        <span className="flex items-center justify-end gap-1 text-sm text-success">
          <CheckCircle2 aria-hidden="true" className="size-4" />
          {RECONCILIATION_TEXTS.equal}
        </span>
      ) : (
        <span className="flex items-center justify-end gap-1 text-sm text-warning">
          <TriangleAlert aria-hidden="true" className="size-4" />
          {RECONCILIATION_TEXTS.notEqual}
        </span>
      )}
    </Figure>
  );
}

function BalanceForm({
  data,
  onSaved,
  onLocked,
}: {
  data: Reconciliation;
  onSaved: () => void;
  onLocked: (message: string) => void;
}) {
  const save = useSetStatementBalance();
  const date = formatCalendarDate(data.balances.as_of);
  const form = useForm<StatementBalanceInput, unknown, StatementBalanceValues>({
    resolver: zodResolver(statementBalanceSchema),
    mode: "onTouched",
    defaultValues: { balance_cents: data.balances.statement_cents },
  });

  const onSubmit = async ({ balance_cents }: StatementBalanceValues) => {
    try {
      await save.mutateAsync({ accountId: data.account.id, month: data.month, balanceCents: balance_cents });
    } catch (error) {
      if (isApiError(error) && error.code === "period_closed") onLocked(error.message);
      throw error;
    }
    notify.success(RECONCILIATION_TEXTS.balanceSaved);
    onSaved();
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={BALANCE_ERRORS} warnOnLeave={false} className="gap-3">
      <FormField
        control={form.control}
        name="balance_cents"
        label={RECONCILIATION_TEXTS.statementBalance(date)}
        render={({ field, controlProps }) => (
          <MoneyInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
            className="max-md:h-11"
          />
        )}
      />
      <SubmitButton pendingLabel={RECONCILIATION_TEXTS.savingBalance} variant="outline" className="self-start max-md:h-11">
        {RECONCILIATION_TEXTS.saveBalance}
      </SubmitButton>
    </Form>
  );
}

function StatementBalanceFigure({
  data,
  editable,
  onLocked,
}: {
  data: Reconciliation;
  editable: boolean;
  onLocked: (message: string) => void;
}) {
  const [fixing, setFixing] = useState(false);
  const date = formatCalendarDate(data.balances.as_of);
  const label = RECONCILIATION_TEXTS.statementBalance(date);
  const source = data.statement?.balance_source ?? null;
  const missing = data.balances.statement_cents === null;

  if ((missing || fixing) && editable) {
    return (
      <Alert variant="warning" className="h-full">
        <TriangleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-col gap-3 text-foreground">
          <p className="text-warning">{RECONCILIATION_TEXTS.balanceMissing(date)}</p>
          <BalanceForm data={data} onSaved={() => setFixing(false)} onLocked={onLocked} />
        </AlertDescription>
      </Alert>
    );
  }

  return (
    <Figure label={label}>
      <DisplayValue value={data.balances.statement_cents} />
      {source === "file" ? (
        <span className="text-right text-sm text-muted-foreground">{RECONCILIATION_TEXTS.fromFile}</span>
      ) : null}
      {source === "typed" ? (
        <span className="flex flex-wrap items-center justify-end gap-2 text-sm text-muted-foreground">
          {RECONCILIATION_TEXTS.typedBy(data.statement?.balance_typed_by_name ?? null)}
          {editable ? (
            <Button type="button" variant="link" size="sm" className="h-auto p-0 max-md:min-h-11" onClick={() => setFixing(true)}>
              {RECONCILIATION_TEXTS.fix}
            </Button>
          ) : null}
        </span>
      ) : null}
    </Figure>
  );
}

export function StatementFigures({
  data,
  editable,
  onLocked,
}: {
  data: Reconciliation;
  editable: boolean;
  onLocked: (message: string) => void;
}) {
  const date = formatCalendarDate(data.balances.as_of);
  return (
    <section aria-label={RECONCILIATION_TEXTS.difference} className="grid gap-3 md:grid-cols-3">
      <StatementBalanceFigure data={data} editable={editable} onLocked={onLocked} />
      <Figure label={RECONCILIATION_TEXTS.systemBalance(date)}>
        <DisplayValue value={data.balances.system_cents} />
      </Figure>
      <DifferenceFigure value={data.balances.difference_cents} />
    </section>
  );
}

export function CashFigures({
  data,
  counted,
  onCountedChange,
  canCount,
}: {
  data: Reconciliation;
  counted: NumberFieldValue;
  onCountedChange: (value: NumberFieldValue) => void;
  canCount: boolean;
}) {
  const date = formatCalendarDate(data.balances.as_of);
  const closed = data.state === "closed";
  const countedValue = closed ? (data.close?.compared_balance_cents ?? null) : typeof counted === "number" ? counted : null;
  const difference = countedValue === null ? null : countedValue - data.balances.system_cents;
  return (
    <section aria-label={RECONCILIATION_TEXTS.difference} className="grid gap-3 md:grid-cols-3">
      <Figure label={RECONCILIATION_TEXTS.systemBalance(date)}>
        <DisplayValue value={data.balances.system_cents} />
      </Figure>
      {canCount && !closed ? (
        <div className="flex flex-col gap-2 rounded-lg border p-4">
          <Label htmlFor="counted-balance">{RECONCILIATION_TEXTS.countedBalance(date)}</Label>
          <MoneyInput
            id="counted-balance"
            value={counted}
            onChange={onCountedChange}
            aria-required
            className="max-md:h-11"
          />
        </div>
      ) : (
        <Figure label={RECONCILIATION_TEXTS.countedBalance(date)}>
          <DisplayValue value={countedValue} />
          {countedValue === null ? (
            <span className="text-right text-sm text-muted-foreground">{RECONCILIATION_TEXTS.ownerCounts}</span>
          ) : null}
        </Figure>
      )}
      <DifferenceFigure value={difference} />
    </section>
  );
}
