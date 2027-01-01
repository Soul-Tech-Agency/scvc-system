"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info, Minus, Plus, TriangleAlert } from "lucide-react";
import { useEffect, useEffectEvent, useMemo, useRef, useState, type ComponentProps, type ReactNode, type Ref } from "react";
import { useForm, useFormState, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { EarlierRecordActions } from "@/components/shared/earlier-record-actions";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { MonthInput } from "@/components/shared/month-input";
import { NumberTextInput } from "@/components/shared/number-text-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { StepForm, type StepDefinition, type StepSubmitContext } from "@/components/shared/step-form";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { getActiveCompanyId } from "@/lib/active-company";
import { ApiError, isApiError } from "@/lib/api/api-error";
import {
  ALREADY_SAVED_MESSAGE,
  REGISTER_KEY_ERRORS,
  RENEWED_CODE,
  isFirstAnswerLost,
  isLostAnswer,
  mayHaveBeenSaved,
  useRegisterKey,
  useRegisterKeys,
} from "@/lib/api/register-key";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { FORM_ALERT_ERROR, type ApiErrorOptions } from "@/lib/form-errors";
import { currentMonthInBrasilia, formatYearMonth, isYearMonth } from "@/lib/month";
import { LONG_TOAST_DURATION, notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { partnerKeys } from "@/lib/records/partners";
import { useFormRouter } from "@/lib/use-form-router";
import { useRegisterOutcome } from "@/lib/use-register-outcome";
import { isCalendarDate } from "@/lib/validators";

import { payableFrom, useAccounts } from "../api/accounts";
import { CATEGORY_PAGE_SIZE, useCategories } from "../api/categories";
import {
  REGISTER_EMPLOYEE_PAYMENT_PATH,
  fetchMonthSalary,
  type MonthSalary,
  isPartlyPaid,
  mayBePart,
  openSalaryOf,
  type OpenSalary,
  scheduledSalaryQueryOptions,
  useAdvanceSplit,
  useAdvancesStoppedBySalary,
  useEmploymentKind,
  useOpenScheduledSalary,
  useRegisterEmployeePayment,
  useScheduledSalaryLaunched,
  type AdvanceSplit,
  type SalaryDuplicate,
  type ScheduledSalaryOutcome,
} from "../api/employee-payments";
import { cardKeys, categoryKeys, employeePaymentKeys, financeAccountKeys } from "../api/keys";
import { REGISTER_SETTLEMENT_PATH, useRegisterSettlement } from "../api/settlements";
import { CARD_TEXTS, paidOnCreditText } from "../lib/card-texts";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import {
  paidWithOf,
  useClearGoneCard,
  usePayingCards,
  useSentPayment,
  type PaidWith,
  type PayingCards,
} from "../lib/use-paid-with";
import { CardInstallmentsField } from "./card-installments-field";
import {
  EMPLOYEE_PAYMENT_KINDS,
  EMPLOYEE_PAYMENT_KIND_LABELS,
  defaultReferenceMonth,
  halfDaysText,
  needsSeveralSalaries,
  referenceMonthEcho,
  referenceMonthHelp,
  referenceMonthLabel,
  salaryMonthCheckText,
  paymentTitleDescription,
  perDayAmount,
} from "../lib/employee-payments";
import { ACCOUNTS_NO_PERMISSION, CATEGORIES_NO_PERMISSION } from "../lib/labels";
import { OPERATION_PATHS, employeePaymentPath, titleHref } from "../lib/paths";
import { usePoliteText } from "../lib/use-polite-text";
import { PERIOD_CLOSED, errorMonth } from "../period-close/lib/errors";
import { closeMonthPath } from "../period-close/lib/paths";
import { LOCK_TEXTS } from "../period-close/lib/texts";
import {
  MAX_HALF_DAYS,
  NOTES_MAX,
  employeePaymentSchema,
  parseHalfDays,
  type EmployeePaymentInput,
  type EmployeePaymentValues,
} from "../schemas/employee-payment-schema";
import { AccountSelect } from "./account-select";
import { CategorySelect } from "./category-select";
import { InfoNotice } from "./detail-parts";
import { useOverContractConfirm } from "./over-contract-confirm";
import { SALARY_PART_TEXTS, advanceNotTakenText, salaryPartDone, useSalaryPartQuestion } from "./salary-part-dialog";
import { coversWhatIsLeft, needsWholeSalaryConfirm, useSalaryToLaunchQuestion } from "./salary-to-launch-dialog";
import { RadioField } from "@/components/shared/radio-field";

export const EMPLOYEE_PAYMENT_FORM_TEXTS = {
  title: "Registrar pagamento a funcionário",
  breadcrumb: "Registrar pagamento",
  stepPayment: "O pagamento",
  stepTitle: "A conta",
  submit: "Registrar pagamento",
  pending: "Registrando…",
  another: "Registrar e adicionar outro",
  done: "Pagamento registrado.",
  leftBeforeSaving: "O pagamento não foi registrado: você saiu da tela antes de o mês ser conferido.",
  cleared: "Pagamento registrado. Formulário limpo.",
  advanceHelp:
    "Cada vale é um pagamento. Ele é descontado do salário do mês de referência, quando o salário é lançado automaticamente.",
  advanceGoesOnHelp:
    "Cada vale é um pagamento. Ele é descontado do salário do mês de referência e, se não couber, dos próximos.",
  correctMonth: "Corrigir o mês",
  daysHelp: "Dias inteiros ou meios dias.",
  payment: "Como foi pago",
  toPay: "A pagar",
  paid: "Já foi pago",
  expenseHint: "Escolha uma categoria de despesa.",
  visibility: "Quem vê Contas a pagar vê este pagamento.",
  salaryCategory: "Salários",
  salaryStays: "Salário não passa para outro mês, porque trocaria o salário automático dele.",
  thirteenthStays: "13º salário não passa para outro mês: a folha usa o mês para saber se é a 1ª ou a 2ª parcela.",
  lateNoteDropped: "A observação sobre o mês fechado foi retirada.",
  clearedButNote: "Formulário limpo, menos a observação do mês fechado.",
};

export function salaryAutoCancelNotice(month: string): string {
  return `Já existe um salário lançado automaticamente para ${formatYearMonth(month)}. Ao registrar este pagamento, ele será cancelado.`;
}

export function salaryPartNotice(month: string): string {
  return `Já existe um salário lançado automaticamente para ${formatYearMonth(month)}. Se este pagamento for uma parte dele, você escolhe ao registrar.`;
}

export function salarySettledNotice(month: string): string {
  return `Já existe um salário lançado para ${formatYearMonth(month)}. Ele já tem baixa e não será cancelado. Confira se este pagamento não fica repetido.`;
}

export function advanceDeductedNotice(month: string): string {
  return `Este vale será descontado do salário de ${formatYearMonth(month)}, que ainda não foi pago.`;
}

export function salaryKeptNotice(month: string): string {
  return `O salário de ${formatYearMonth(month)} já tem pagamento e não muda.`;
}

export function advanceByHandNotice(month: string, amount: number): string {
  return `${salaryKeptNotice(month)} Este vale não será descontado: acerte ${formatMoney(amount)} à mão.`;
}

const SPLIT_UNREAD = "Não foi possível conferir se este vale passa para o próximo salário.";

export function advanceMovedNotice(month: string, refused: string): string {
  return `O vale conta no salário de ${formatYearMonth(month)}, não no de ${formatYearMonth(refused)}. Se você digitar esse salário à mão, desconte o vale nele.`;
}

const SPLIT_LIST = new Intl.ListFormat("pt-BR", { type: "conjunction" });

const NEXT_SALARY = "Este vale será descontado do próximo salário.";

function whyNotTaken(reason: AdvanceSplit["no_deduction_reason"], month: string): string | null {
  switch (reason) {
    case "salary_paid":
      return salaryKeptNotice(month);
    case "month_closed":
      return `O mês está fechado e o salário de ${formatYearMonth(month)} não muda.`;
    case "salary_used_up":
      return `O salário de ${formatYearMonth(month)} já foi todo usado por outros descontos.`;
    default:
      return null;
  }
}

function nothingTakenNotice(reason: AdvanceSplit["no_deduction_reason"], month: string): string {
  const why = whyNotTaken(reason, month);
  if (why) return `${why} ${NEXT_SALARY}`;
  if (reason === "salary_not_launched") return "Este vale será descontado quando o próximo salário for lançado.";
  if (reason === "first_salary_not_launched") {
    return `Este vale será descontado do salário de ${formatYearMonth(month)}, quando ele for lançado. O que passar vai para os próximos salários.`;
  }
  return "Este vale será descontado a partir do próximo salário lançado automaticamente.";
}

export function advanceSplitNotice(
  { deductions, waiting_amount: waiting, no_deduction_reason: reason }: AdvanceSplit,
  month: string,
): string {
  if (deductions.length === 0) return nothingTakenNotice(reason, month);
  const why = whyNotTaken(reason, month);
  const before = why ? `${why} ` : "";
  if (deductions.length === 1 && waiting === 0) return `${before}${advanceDeductedNotice(deductions[0].month)}`;
  const parts = deductions.map((part) => `${formatMoney(part.amount)} do salário de ${formatYearMonth(part.month)}`);
  if (waiting > 0) {
    const severalSalaries = needsSeveralSalaries(waiting, deductions.map(({ amount }) => amount));
    parts.push(`${formatMoney(waiting)} ${severalSalaries ? "dos próximos salários" : "do próximo salário"}`);
  }
  return `${before}Este vale será descontado em mais de um mês: ${SPLIT_LIST.format(parts)}.`;
}

export function launchInText(month: string): string {
  return `Lançar em ${formatYearMonth(month)}`;
}

export function lateNote(month: string): string {
  return `Referente a ${formatYearMonth(month)}, lançado depois do fechamento.`;
}

export function monthMovedText(month: string): string {
  return `Mês de referência mudou para ${formatYearMonth(month)} e a observação foi preenchida. Nada foi salvo ainda.`;
}

export function salaryDuplicateDone(duplicate: SalaryDuplicate | null | undefined): string {
  const month = duplicate ? formatYearMonth(duplicate.reference_month) : "";
  if (duplicate?.outcome === "canceled") {
    return `${EMPLOYEE_PAYMENT_FORM_TEXTS.done} O salário lançado automaticamente de ${month} foi cancelado.`;
  }
  if (duplicate?.outcome === "warning") {
    return `${EMPLOYEE_PAYMENT_FORM_TEXTS.done} Já existe um salário lançado para ${month}. Ele já tem baixa e não foi cancelado. Confira se o pagamento não ficou repetido.`;
  }
  return EMPLOYEE_PAYMENT_FORM_TEXTS.done;
}

export const SALARY_QUESTION_TEXTS = {
  title: "Cancelar o salário automático?",
  confirm: "Registrar assim mesmo",
  back: "Voltar",
};

export function anotherSalaryTitle(month: string): string {
  return `Registrar outro salário de ${formatYearMonth(month)}?`;
}

const FORM_ID = "pagamento-a-funcionario";
const DRAFT_VERSION = 1;
const SALARY_ALREADY_PAID = "salary_month_already_paid";
const SALARY_MONTH_CHANGED = "salary_month_changed";

const API_ERRORS: ApiErrorOptions<EmployeePaymentInput> = {
  codes: {
    partner_not_employee: "employee",
    category_kind_mismatch: "category",
    salary_smaller_than_automatic: "alert",
    [SALARY_ALREADY_PAID]: "alert",
    [SALARY_MONTH_CHANGED]: "alert",
    card_account_changed: "paidAccount",
    card_has_bills: "paidAccount",
    card_before_start: "paidOn",
    not_found: "alert",
    forbidden: "alert",
    conflict: "toast",
    settlement_exceeds_installment: "alert",
    [PERIOD_CLOSED]: "none",
    ...REGISTER_KEY_ERRORS,
  },
  fields: {
    employee_id: "employee",
    kind: "kind",
    days: "days",
    reference_month: "month",
    amount: "amount",
    due_on: "dueOn",
    notes: "notes",
    category_id: "category",
    "paid_from.account_id": "paidAccount",
    "paid_from.settled_on": "paidOn",
    "paid_from.card_id": "paidAccount",
    "paid_from.installments": "cardInstallments",
    paid_from: "paidAccount",
    account_id: "paidAccount",
    settled_on: "paidOn",
    card_id: "paidAccount",
    installments: "cardInstallments",
  },
};

const CLOSED_DATE_FIELDS: Partial<Record<string, "dueOn" | "paidOn">> = {
  due_on: "dueOn",
  "paid_from.settled_on": "paidOn",
};

type ClosedRefusal = { month: string | null; onReferenceMonth: boolean; launchIn: string };

type Purpose =
  | { kind: "part"; titleId: string }
  | { kind: "advance" | "whole" | "other" | "payment"; monthSeen?: string | null };

const ANSWERED_BY: Partial<Record<string, Purpose["kind"]>> = {
  salary_smaller_than_automatic: "whole",
  [SALARY_ALREADY_PAID]: "other",
};

type Done = { alreadySaved: boolean; duplicate: SalaryDuplicate | null; text: string; path: string };

const nothingSent = () => new ApiError({ status: 422, code: RENEWED_CODE, message: "" });

const leftBeforeSaving = () =>
  new ApiError({ status: 422, code: "left_before_saving", message: EMPLOYEE_PAYMENT_FORM_TEXTS.leftBeforeSaving });

type PaymentForm = UseFormReturn<EmployeePaymentInput, unknown, EmployeePaymentValues>;

function defaultsOf(today: string, month: string, keep?: Partial<EmployeePaymentInput>): EmployeePaymentInput {
  return {
    employee: null,
    kind: keep?.kind ?? "salary",
    days: "",
    month: keep?.month ?? month,
    amount: null,
    payment: keep?.payment ?? "due",
    dueOn: keep?.dueOn ?? today,
    paidAccount: keep?.paidAccount ?? null,
    paidOn: keep?.paidOn ?? today,
    cardInstallments: "1",
    category: keep?.category ?? null,
    notes: keep?.notes ?? "",
  };
}

function firstName(name: string): string {
  return name.trim().split(/\s+/)[0] ?? name;
}

type ConsequenceValues = {
  kind?: string | null;
  days?: string;
  month?: string;
  amount?: unknown;
  payment?: string;
  dueOn?: string;
  paidOn?: string;
};

export type LaunchLookup = ScheduledSalaryOutcome | "unavailable";

function salaryLaunchSentence(values: ConsequenceValues, outcome: LaunchLookup): string {
  if (values.kind !== "salary" || outcome === null || !isYearMonth(values.month)) return "";
  const month = formatYearMonth(values.month);
  if (outcome === "unavailable") {
    return `Ao registrar, se houver um salário lançado automaticamente de ${month} sem baixa, ele será cancelado. `;
  }
  return outcome === "canceled"
    ? `O salário lançado automaticamente de ${month} será cancelado. `
    : `Já existe um salário lançado para ${month}, que não será cancelado. `;
}

export function consequenceText(
  values: ConsequenceValues,
  accountName: string | null,
  outcome: LaunchLookup = null,
  creditCard: string | null = null,
): string | null {
  const days = values.kind === "daily_wage" ? parseHalfDays(values.days ?? "") : null;
  if (values.payment === "paid") {
    if (typeof values.amount !== "number" || !isCalendarDate(values.paidOn ?? "")) return null;
    if (creditCard) {
      return `${paidOnCreditText(creditCard, values.amount)} ${salaryLaunchSentence(values, outcome)}${EMPLOYEE_PAYMENT_FORM_TEXTS.visibility}`;
    }
    if (!accountName) return null;
    return `A conta a pagar nasce já paga: saem ${formatMoney(values.amount)} da conta ${accountName} em ${formatCalendarDate(values.paidOn)}. ${salaryLaunchSentence(values, outcome)}${EMPLOYEE_PAYMENT_FORM_TEXTS.visibility}`;
  }
  if (!values.kind || !isYearMonth(values.month) || !isCalendarDate(values.dueOn ?? "")) return null;
  const description = paymentTitleDescription(values.kind, values.month, days === null ? null : days / 2);
  return `A conta a pagar será descrita como “${description}” e vence em ${formatCalendarDate(values.dueOn)}. ${salaryLaunchSentence(values, outcome)}${EMPLOYEE_PAYMENT_FORM_TEXTS.visibility}`;
}

function useAsksPart(values: { kind?: string | null; employee?: string | null; month?: string; amount?: unknown }): boolean {
  const canReadPayments = useCan("employee_payment:read");
  const canSettle = useCan("settlement:create");
  const salary = useOpenScheduledSalary(
    values.kind === "salary" ? (values.employee ?? null) : null,
    values.month ?? null,
    { enabled: canReadPayments && canSettle },
  );
  return (
    canReadPayments &&
    canSettle &&
    typeof values.amount === "number" &&
    values.amount > 0 &&
    mayBePart(salary.data, values.amount)
  );
}

function halfDaysToText(halves: number): string {
  return halfDaysText(halves).split(" ")[0] ?? "";
}

export function DaysInput({
  value,
  onChange,
  ref,
  ...props
}: Omit<ComponentProps<"input">, "value" | "onChange" | "ref"> & {
  value: string;
  onChange: (value: string) => void;
  ref?: Ref<HTMLInputElement>;
}) {
  const halves = parseHalfDays(value) ?? 0;
  const step = (delta: number) => {
    const next = Math.min(Math.max(halves + delta, 1), MAX_HALF_DAYS);
    onChange(halfDaysToText(next));
  };
  return (
    <div className="flex items-center gap-2">
      <Button
        type="button"
        variant="outline"
        size="icon"
        className="max-md:size-11"
        aria-label="Menos meio dia"
        disabled={props.disabled || halves <= 1}
        onClick={() => step(-1)}
      >
        <Minus aria-hidden="true" />
      </Button>
      <NumberTextInput
        {...props}
        ref={ref}
        inputMode="decimal"
        className="w-24 text-right tabular-nums"
        value={value}
        sanitize={(text) => text.replace(/[^\d,.]/g, "")}
        onChange={onChange}
      />
      <Button
        type="button"
        variant="outline"
        size="icon"
        className="max-md:size-11"
        aria-label="Mais meio dia"
        disabled={props.disabled || halves >= MAX_HALF_DAYS}
        onClick={() => step(1)}
      >
        <Plus aria-hidden="true" />
      </Button>
      <span className="text-sm text-muted-foreground">dias</span>
    </div>
  );
}

function MovedNotice({ text }: { text: string }) {
  if (text === "") return null;
  return (
    <Alert variant="info" role="note">
      <Info aria-hidden="true" />
      <AlertDescription>{text}</AlertDescription>
    </Alert>
  );
}

function usePaymentSplit(form: PaymentForm) {
  const [kind, employee, month, amount] = useWatch({
    control: form.control,
    name: ["kind", "employee", "month", "amount"],
  });
  const canReadPayments = useCan("employee_payment:read");
  return useAdvanceSplit(employee, month, typeof amount === "number" ? amount : null, {
    enabled: kind === "advance" && canReadPayments,
  });
}

function LaunchedNotice({ form, movedFrom }: { form: PaymentForm; movedFrom: string | null }) {
  const [kind, employee, month, amount] = useWatch({
    control: form.control,
    name: ["kind", "employee", "month", "amount"],
  });
  const canReadPayments = useCan("employee_payment:read");
  const launched = useScheduledSalaryLaunched(kind === "salary" || kind === "advance" ? employee : null, month, {
    enabled: canReadPayments,
  });
  const asksPart = useAsksPart({ kind, employee, month, amount });
  const split = usePaymentSplit(form);
  const staysInItsMonth = split.data === null && !split.isPlaceholderData;
  const stopped = useAdvancesStoppedBySalary(employee, month, { enabled: kind === "salary" && canReadPayments });
  const lines: string[] = [];
  if (kind === "advance" && split.data && !split.isError) {
    if (!split.isPlaceholderData && !split.isFetching) lines.push(advanceSplitNotice(split.data, month));
  } else if (kind === "advance") {
    if (launched.data === "canceled") lines.push(advanceDeductedNotice(month));
    if (launched.data === "warning") {
      if (staysInItsMonth && typeof amount === "number") lines.push(advanceByHandNotice(month, amount));
      else lines.push(salaryKeptNotice(month));
      if (split.isError) lines.push(SPLIT_UNREAD);
    } else if (movedFrom !== null && !launched.isLoading) lines.push(advanceMovedNotice(month, movedFrom));
  } else if (asksPart) {
    lines.push(salaryPartNotice(month));
  } else if (launched.data) {
    lines.push(launched.data === "canceled" ? salaryAutoCancelNotice(month) : salarySettledNotice(month));
  }
  if (kind === "salary" && !asksPart && stopped) lines.push(advanceNotTakenText(stopped));
  if (lines.length === 0) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>{lines.join(" ")}</AlertDescription>
    </Alert>
  );
}

function PaymentStep({
  form,
  suggestion,
  moved,
  movedFrom,
  onEmployee,
  onKindTouched,
  onKindChange,
  onMonthTouched,
  currentMonth,
}: {
  form: PaymentForm;
  suggestion: string | null;
  moved: string;
  movedFrom: string | null;
  onEmployee: (name: string | null) => void;
  onKindTouched: () => void;
  onKindChange: (kind: string) => void;
  onMonthTouched: () => void;
  currentMonth: string;
}) {
  const kind = useWatch({ control: form.control, name: "kind" });
  const days = useWatch({ control: form.control, name: "days" });
  const amount = useWatch({ control: form.control, name: "amount" });
  const daily = kind === "daily_wage";
  const monthValue = useWatch({ control: form.control, name: "month" });
  const halves = daily ? parseHalfDays(days) : null;
  const echo = typeof monthValue === "string" ? referenceMonthEcho(kind, monthValue) : null;

  const split = usePaymentSplit(form);
  const advanceHelp = split.data && !split.isError
    ? EMPLOYEE_PAYMENT_FORM_TEXTS.advanceGoesOnHelp
    : EMPLOYEE_PAYMENT_FORM_TEXTS.advanceHelp;

  const perDay = halves !== null && typeof amount === "number" && amount > 0 ? perDayAmount(amount, halves) : null;

  return (
    <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
      <FormField
        control={form.control}
        name="employee"
        label="Funcionário"
        render={({ field, controlProps }) => (
          <PartnerCombobox
            {...controlProps}
            ref={field.ref}
            type="employee"
            value={field.value}
            onChange={(next, partner) => {
              onEmployee(partner?.name ?? null);
              field.onChange(next);
            }}
            onBlur={field.onBlur}
          />
        )}
      />
      <FormField
        control={form.control}
        name="kind"
        label="Tipo"
        description={
          kind === "advance" ? advanceHelp : (suggestion ?? undefined)
        }
        render={({ field, controlProps }) => (
          <Select
            value={field.value ?? ""}
            onValueChange={(next) => {
              onKindTouched();
              field.onChange(next);
              onKindChange(next);
            }}
          >
            <SelectTrigger {...controlProps} ref={field.ref} onBlur={field.onBlur} className="h-11 w-full">
              <SelectValue placeholder="Escolha o tipo" />
            </SelectTrigger>
            <SelectContent>
              {EMPLOYEE_PAYMENT_KINDS.map((each) => (
                <SelectItem key={each} value={each}>
                  {EMPLOYEE_PAYMENT_KIND_LABELS[each]}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}
      />
      {daily ? (
        <FormField
          control={form.control}
          name="days"
          label="Dias pagos"
          description={EMPLOYEE_PAYMENT_FORM_TEXTS.daysHelp}
          render={({ field, controlProps }) => (
            <DaysInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
      ) : null}
      <div className="flex flex-col gap-2">
        <FormField
          control={form.control}
          name="month"
          label={referenceMonthLabel(kind)}
          description={
            <>
              {echo ? <span className="block">{echo}</span> : null}{" "}
              <span className="block">{referenceMonthHelp(kind, currentMonth)}</span>
            </>
          }
          render={({ field, controlProps }) => (
            <MonthInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={(next) => {
                field.onChange(next);
                onMonthTouched();
              }}
              onBlur={field.onBlur}
            />
          )}
        />
        <LaunchedNotice form={form} movedFrom={movedFrom} />
        <MovedNotice text={moved} />
      </div>
      <div className="flex flex-col gap-1">
        <FormField
          control={form.control}
          name="amount"
          label="Valor"
          render={({ field, controlProps }) => (
            <MoneyInput
              {...controlProps}
              ref={field.ref}
              name={field.name}
              value={field.value}
              onChange={field.onChange}
              onBlur={field.onBlur}
            />
          )}
        />
        {perDay !== null ? (
          <p className="text-sm text-muted-foreground">
            <Money value={perDay} /> por dia
          </p>
        ) : null}
      </div>
    </div>
  );
}

function whyItStays(kind: string | null): string | null {
  if (kind === "salary") return EMPLOYEE_PAYMENT_FORM_TEXTS.salaryStays;
  return kind === "thirteenth_salary" ? EMPLOYEE_PAYMENT_FORM_TEXTS.thirteenthStays : null;
}

function ClosedMonthActions({
  form,
  closed,
  closeLink,
  onLaunchNow,
}: {
  form: PaymentForm;
  closed: ClosedRefusal;
  closeLink: ReactNode;
  onLaunchNow: (refusedMonth: string) => void;
}) {
  const { errors } = useFormState({ control: form.control });
  const kind = useWatch({ control: form.control, name: "kind" });
  if (errors.root?.api?.type !== PERIOD_CLOSED) return null;
  const stays = closed.onReferenceMonth ? whyItStays(kind) : null;
  const movable = closed.onReferenceMonth && !stays && closed.month !== closed.launchIn ? closed.month : null;
  if (!stays && !movable && !closeLink) return null;
  return (
    <div className="flex flex-col items-start gap-2">
      {stays ? <p className="text-sm text-muted-foreground">{stays}</p> : null}
      {movable ? (
        <Button type="button" variant="outline" className="max-md:w-full" onClick={() => onLaunchNow(movable)}>
          {launchInText(closed.launchIn)}
        </Button>
      ) : null}
      {closeLink}
    </div>
  );
}

function TitleStep({
  form,
  cards,
  closeLink,
  moved,
  movedFrom,
  onDateChange,
  onFixMonth,
}: {
  form: PaymentForm;
  cards: PayingCards;
  closeLink: ReactNode;
  moved: string;
  movedFrom: string | null;
  onDateChange: () => void;
  onFixMonth: () => void;
}) {
  const canReadAccounts = useCan("account:read");
  const values = useWatch({ control: form.control });
  const paid = values.payment === "paid";
  const accounts = useAccounts(undefined, { enabled: canReadAccounts && paid });
  const { rows: list, only: onlyAccount } = payableFrom(accounts.data);
  const card = cards.find(values.paidAccount);
  const account = list.find((each) => each.id === values.paidAccount) ?? null;
  const canReadPayments = useCan("employee_payment:read");
  const launched = useScheduledSalaryLaunched(
    values.kind === "salary" ? (values.employee ?? null) : null,
    typeof values.month === "string" ? values.month : null,
    { enabled: canReadPayments },
  );
  const lookupMade = !launched.isPending && !launched.isError && canReadPayments;
  const lookupUnavailable =
    values.kind === "salary" && Boolean(values.employee) && isYearMonth(values.month) && (!canReadPayments || launched.isError);
  const asksPart = useAsksPart(values);
  const known = lookupMade && !asksPart ? (launched.data ?? null) : null;
  const lookup: LaunchLookup = lookupUnavailable ? "unavailable" : known;
  const text = consequenceText(
    values,
    card?.bank_account_name ?? account?.name ?? null,
    lookup,
    card?.credit ? card.name : null,
  );
  const monthCheck =
    values.kind === "salary" && typeof values.month === "string"
      ? salaryMonthCheckText(values.month, (paid ? values.paidOn : values.dueOn) ?? "", paid)
      : null;
  const polite = usePoliteText(text ?? "");
  useClearGoneCard(paid ? values.paidAccount : null, cards, () => form.setValue("paidAccount", null));

  useEffect(() => {
    if (onlyAccount === null || cards.isPending || cards.rows.length > 0) return;
    if (form.getValues("paidAccount") === null) form.setValue("paidAccount", onlyAccount);
  }, [onlyAccount, cards.isPending, cards.rows.length, form]);

  return (
    <div className="flex flex-col gap-4">
      <RadioField
        control={form.control}
        name="payment"
        legend={EMPLOYEE_PAYMENT_FORM_TEXTS.payment}
        options={[
          { value: "due", label: EMPLOYEE_PAYMENT_FORM_TEXTS.toPay },
          { value: "paid", label: EMPLOYEE_PAYMENT_FORM_TEXTS.paid },
        ]}
        className="md:grid-cols-2"
      />
      <div className="grid grid-cols-1 gap-4 *:min-w-0 md:grid-cols-2">
        {paid ? (
          <>
            <FormField
              control={form.control}
              name="paidAccount"
              label={cards.rows.length > 0 ? CARD_TEXTS.paidWith : "Pago com a conta"}
              render={({ field, controlProps }) => (
                <AccountSelect
                  {...controlProps}
                  cards
                  creditCards={CREDIT_CARDS_OFFERED}
                  savedCard={card}
                  ref={field.ref}
                  value={field.value}
                  onChange={(next) => {
                    field.onChange(next);
                    if (form.getFieldState("paidOn").error?.type === PERIOD_CLOSED) form.clearErrors("paidOn");
                  }}
                  onBlur={field.onBlur}
                />
              )}
            />
            <FormField
              control={form.control}
              name="paidOn"
              label="Data do pagamento"
              errorHint={(type) => (type === PERIOD_CLOSED ? closeLink : null)}
              render={({ field, controlProps }) => (
                <DateInput
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={(next) => {
                    field.onChange(next);
                    onDateChange();
                  }}
                  onBlur={field.onBlur}
                />
              )}
            />
          </>
        ) : (
          <FormField
            control={form.control}
            name="dueOn"
            label="Vencimento"
            errorHint={(type) => (type === PERIOD_CLOSED ? closeLink : null)}
            render={({ field, controlProps }) => (
              <DateInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={(next) => {
                  field.onChange(next);
                  onDateChange();
                }}
                onBlur={field.onBlur}
              />
            )}
          />
        )}
        <FormField
          control={form.control}
          name="category"
          label="Categoria"
          errorHint={(type) => (type === "category_kind_mismatch" ? EMPLOYEE_PAYMENT_FORM_TEXTS.expenseHint : null)}
          render={({ field, controlProps }) => (
            <CategorySelect
              {...controlProps}
              ref={field.ref}
              kind="expense"
              forEmployeePayment
              value={field.value}
              onChange={(next) => field.onChange(next)}
              onBlur={field.onBlur}
            />
          )}
        />
      </div>
      {paid ? (
        <CardInstallmentsField
          control={form.control}
          name="cardInstallments"
          card={card}
          installments={values.cardInstallments}
          amount={typeof values.amount === "number" ? values.amount : 0}
          date={values.paidOn ?? ""}
        />
      ) : null}
      <MovedNotice text={moved} />
      <FormField
        control={form.control}
        name="notes"
        label="Observações"
        optional
        description={`${values.notes?.length ?? 0}/${NOTES_MAX}`}
        render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={2} />}
      />
      {values.kind === "advance" ? <LaunchedNotice form={form} movedFrom={movedFrom} /> : null}
      {monthCheck ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription className="flex flex-col items-start gap-2">
            <span>{monthCheck}</span>
            <Button type="button" variant="outline" size="sm" className="max-md:min-h-11 max-md:w-full" onClick={onFixMonth}>
              {EMPLOYEE_PAYMENT_FORM_TEXTS.correctMonth}
            </Button>
          </AlertDescription>
        </Alert>
      ) : null}
      {text ? (
        <Alert variant="info">
          <Info aria-hidden="true" />
          <AlertDescription>{text}</AlertDescription>
        </Alert>
      ) : null}
      <p role="status" className="sr-only">
        {polite}
      </p>
    </div>
  );
}

function EmployeePaymentForm() {
  const router = useFormRouter();
  const queryClient = useQueryClient();
  const [today] = useState(() => todayInBrasilia());
  const [month] = useState(() => currentMonthInBrasilia());
  const sentPayment = useSentPayment();
  const cards = usePayingCards(sentPayment.card);
  const schema = useMemo(
    () => employeePaymentSchema({ withCards: cards.rows.length > 0, isCreditCard: cards.isCredit }),
    [cards.rows.length, cards.isCredit],
  );
  const form = useForm<EmployeePaymentInput, unknown, EmployeePaymentValues>({
    resolver: zodResolver(schema),
    mode: "onTouched",
    defaultValues: defaultsOf(today, defaultReferenceMonth("salary", month)),
  });
  const register = useRegisterEmployeePayment();
  const { companyId, renew: renewKey } = useRegisterKey(REGISTER_EMPLOYEE_PAYMENT_PATH);
  const outcome = useRegisterOutcome();
  const answerLost = useRef(false);
  const salaryQuestion = useOverContractConfirm(SALARY_QUESTION_TEXTS);
  const salaryConfirmed = useRef<string | null>(null);
  const partQuestion = useSalaryPartQuestion();
  const toLaunchQuestion = useSalaryToLaunchQuestion();
  const settle = useRegisterSettlement();
  const settlementKeyOf = useRegisterKeys(REGISTER_SETTLEMENT_PATH);
  const [unanswered, setUnanswered] = useState<{ typed: string; purpose: Purpose } | null>(null);
  const partSent = unanswered?.purpose.kind === "part" ? unanswered.purpose : null;
  const canReadPartners = useCan("partner:read");
  const canReadCategories = useCan("category:read");
  const canReadAccounts = useCan("account:read");
  const canReadEmployees = useCan("employee:read");
  const canReadPayments = useCan("employee_payment:read");
  const canSettle = useCan("settlement:create");
  const canReadTitles = useCan("title:read");
  const isOwner = useIsOwner();
  const [closed, setClosed] = useState<ClosedRefusal | null>(null);
  const [moved, setMoved] = useState("");
  const [movedFrom, setMovedFrom] = useState<string | null>(null);
  const writtenNote = useRef("");
  const carried = useRef({ note: "", month: "", dueOn: "", paidOn: "" });
  const leavePath = canReadPayments ? OPERATION_PATHS.employeePayments : "/";
  const employee = useWatch({ control: form.control, name: "employee" });
  const payment = useWatch({ control: form.control, name: "payment" });
  const employment = useEmploymentKind(employee, { enabled: canReadEmployees });
  const categories = useCategories(
    { page: 1, per_page: CATEGORY_PAGE_SIZE, kind: "expense" },
    { enabled: canReadCategories },
  );
  const kindTouched = useRef(false);
  const monthTouched = useRef(false);
  const announcement = useRef(EMPLOYEE_PAYMENT_FORM_TEXTS.cleared);
  const monthDirty = Boolean(form.formState.dirtyFields.month);
  const applyDefaultMonth = useEffectEvent((kind: string) => {
    if (!monthTouched.current && !monthDirty) form.setValue("month", defaultReferenceMonth(kind, month));
  });
  const applyKindMonth = (kind: string) => {
    if (!monthTouched.current) form.setValue("month", defaultReferenceMonth(kind, month));
  };
  const categoryDefaulted = useRef(false);
  const [employeeName, setEmployeeName] = useState<string | null>(null);
  const [suggested, setSuggested] = useState(false);
  const salaries =
    categories.data?.data.find((category) => category.name === EMPLOYEE_PAYMENT_FORM_TEXTS.salaryCategory) ?? null;

  useEffect(() => {
    if (kindTouched.current || employee === null || employeeName === null || employment.isPending) return;
    const daily = employment.data === "day_laborer";
    const next = daily ? "daily_wage" : "salary";
    form.setValue("kind", next);
    applyDefaultMonth(next);
    setSuggested(daily);
  }, [employee, employeeName, employment.isPending, employment.data, form]);

  useEffect(() => {
    if (categoryDefaulted.current || salaries === null) return;
    categoryDefaulted.current = true;
    if (form.getValues("category") === null) form.setValue("category", salaries.id);
  }, [salaries, form]);

  const blockers = [
    ...(canReadPartners ? [] : [PARTNERS_NO_PERMISSION]),
    ...(canReadCategories ? [] : [CATEGORIES_NO_PERMISSION]),
    ...(payment === "paid" && !canReadAccounts ? [ACCOUNTS_NO_PERMISSION] : []),
  ];

  const suggestion = suggested && employeeName ? `Sugerido: ${firstName(employeeName)} é diarista.` : null;

  const refreshPickers = () =>
    Promise.all([
      queryClient.invalidateQueries({ queryKey: partnerKeys.all }),
      queryClient.invalidateQueries({ queryKey: categoryKeys.all }),
      queryClient.invalidateQueries({ queryKey: financeAccountKeys.all }),
      queryClient.invalidateQueries({ queryKey: cardKeys.all }),
    ]);

  const closeLink =
    isOwner && closed?.month ? <TextLink href={closeMonthPath(closed.month)}>{LOCK_TEXTS.goToClose}</TextLink> : null;

  const launchNow = (refusedMonth: string, launchIn: string) => {
    const typed = form.getValues("notes").trimEnd();
    const note = lateNote(refusedMonth);
    writtenNote.current = note;
    carried.current.note = "";
    monthTouched.current = true;
    form.clearErrors("root");
    form.setValue("month", launchIn, { shouldDirty: true });
    if (!typed.includes(note)) {
      form.setValue("notes", typed === "" ? note : `${typed}\n${note}`, { shouldDirty: true, shouldValidate: true });
    }
    setMoved(monthMovedText(launchIn));
    setMovedFrom(refusedMonth);
    form.setFocus("notes");
  };

  const dropNote = (note: string) => {
    const { notes } = form.getValues();
    if (note === "" || !notes.includes(note)) return;
    form.setValue("notes", notes.replace(note, "").trim(), { shouldDirty: true });
    setMoved(EMPLOYEE_PAYMENT_FORM_TEXTS.lateNoteDropped);
  };

  const dropCarriedNote = () => {
    const { note, ...kept } = carried.current;
    const now = form.getValues();
    const changed =
      (isYearMonth(now.month) && now.month !== kept.month) ||
      (isCalendarDate(now.dueOn) && now.dueOn !== kept.dueOn) ||
      (isCalendarDate(now.paidOn) && now.paidOn !== kept.paidOn);
    if (changed) dropNote(note);
  };

  const askLaunchedPart = async (valid: EmployeePaymentValues, salary: OpenSalary | null): Promise<Purpose | null> => {
    const { employee_id, reference_month: month, amount } = valid;
    if (canReadPayments && !mayBePart(salary, amount)) return { kind: "payment" };
    const answer = await partQuestion.ask({
      employeeId: employee_id,
      month,
      amount,
      salary,
      canSettle,
      paysHere: valid.payment.mode === "paid" && salary?.installments === 1,
      hasNotes: Boolean(valid.notes),
      billHref: salary && canReadTitles ? titleHref(salary.title_id, "payable") : null,
    });
    if (answer === null) return null;
    if (answer === "part" && salary) return { kind: "part", titleId: salary.title_id };
    return { kind: salary && isPartlyPaid(salary) ? "other" : "whole" };
  };

  const askPurpose = async (valid: EmployeePaymentValues): Promise<Purpose | null> => {
    if (valid.kind !== "salary") return { kind: "payment" };
    const { employee_id, reference_month: month, amount } = valid;
    const later = month > currentMonthInBrasilia();
    const readLaunched = async () => {
      if (!canReadPayments) return null;
      const page = await queryClient
        .fetchQuery({ ...scheduledSalaryQueryOptions(employee_id, month), staleTime: 0 })
        .catch(() => null);
      return page && openSalaryOf(page.data);
    };
    const read = async () => {
      const [salary, launched] = await Promise.all([
        fetchMonthSalary({ employee_id, reference_month: month }).catch(() => null),
        readLaunched(),
      ]);
      return { salary, launched };
    };
    const left = () => {
      if (!outcome.hasLeft()) return false;
      outcome.refusedAfterLeaving(leftBeforeSaving());
      return true;
    };
    let now = await read();
    if (left()) return null;
    let purpose: Exclude<Purpose, { kind: "part" }> = { kind: "payment" };
    let asked = false;
    if (later && now.salary?.will_launch) {
      if (!coversWhatIsLeft(now.salary, amount)) {
        const answer = await toLaunchQuestion.ask({ month, salary: now.salary });
        if (answer !== "whole") return answer && { kind: "advance" };
        asked = true;
      }
    } else if (!later || now.salary === null || canReadPayments) {
      const answer = await askLaunchedPart(valid, now.launched);
      if (answer === null || answer.kind === "part") return answer;
      if (answer.kind === "other") return { ...answer, monthSeen: now.salary?.month_seen };
      purpose = answer;
      asked = answer.kind === "whole";
    }
    let seen = now.salary;
    if (asked) now = await read();
    let told: MonthSalary | null | undefined;
    while (!outcome.hasLeft() && needsWholeSalaryConfirm(told, now.salary, amount, later)) {
      const { salary, launched } = now;
      const paidAgain =
        launched && !isPartlyPaid(launched) && launched.advances > 0 && amount >= launched.open_amount ? launched : null;
      const confirmed = await toLaunchQuestion.confirmWhole({
        month,
        amount,
        salary,
        bill: paidAgain && {
          open_amount: paidAgain.open_amount,
          href: canReadTitles ? titleHref(paidAgain.title_id, "payable") : null,
        },
        changed: Boolean(told && salary),
      });
      if (!confirmed) return null;
      told = salary;
      seen = salary;
      now = await read();
    }
    return left() ? null : { ...purpose, monthSeen: (seen ?? now.salary)?.month_seen };
  };

  const payPart = async (
    titleId: string,
    { employee_id, reference_month, amount }: EmployeePaymentValues,
    paid: PaidWith,
    paidOn: string,
  ): Promise<Done> => {
    const { alreadySaved } = await settle.mutateAsync({
      title_id: titleId,
      installment_number: 1,
      ...paid,
      amount,
      interest: 0,
      discount: 0,
      settled_on: paidOn,
      answerLost: answerLost.current,
    });
    const page = await queryClient
      .fetchQuery(scheduledSalaryQueryOptions(employee_id, reference_month))
      .catch(() => null);
    const left = page?.data.find((salary) => salary.title_id === titleId)?.open_amount ?? null;
    return {
      alreadySaved,
      duplicate: null,
      text: salaryPartDone(reference_month, left),
      path: canReadTitles ? titleHref(titleId, "payable") : leavePath,
    };
  };

  const savePayment = async (
    valid: EmployeePaymentValues,
    paid: PaidWith,
    typed: string,
    purpose: Purpose["kind"],
    monthSeen: string | null | undefined,
  ): Promise<Done> => {
    const save = () =>
      register.mutateAsync({
        ...(salaryConfirmed.current === typed ? { confirm_smaller_salary: true } : {}),
        answerLost: answerLost.current,
        employee_id: valid.employee_id,
        kind: purpose === "advance" ? "advance" : valid.kind,
        reference_month: valid.reference_month,
        amount: valid.amount,
        category_id: valid.category_id,
        ...(valid.days !== null ? { days: valid.days } : {}),
        ...(valid.notes ? { notes: valid.notes } : {}),
        ...(monthSeen ? { month_seen: monthSeen } : {}),
        ...(valid.payment.mode === "due"
          ? { due_on: valid.payment.dueOn }
          : { paid_from: { ...paid, settled_on: valid.payment.paidOn } }),
      });
    const saved = await save().catch(async (refusal: unknown) => {
      if (!isApiError(refusal) || !(refusal.code in ANSWERED_BY)) throw refusal;
      const answered = ANSWERED_BY[refusal.code] === purpose;
      const title = refusal.code === SALARY_ALREADY_PAID ? anotherSalaryTitle(valid.reference_month) : undefined;
      if (!answered && (outcome.hasLeft() || !(await salaryQuestion.ask(refusal.message, title)))) throw refusal;
      salaryConfirmed.current = typed;
      return save();
    });
    const duplicate = saved.salary_duplicate ?? null;
    return {
      alreadySaved: saved.alreadySaved,
      duplicate,
      text: salaryDuplicateDone(duplicate),
      path: canReadPayments && !saved.alreadySaved ? employeePaymentPath(saved.data.id) : leavePath,
    };
  };

  const onSubmit = async (valid: EmployeePaymentValues, context: StepSubmitContext) => {
    setMoved("");
    if (blockers.length > 0) return;
    const typed = JSON.stringify(valid);
    const purpose = unanswered?.typed === typed ? unanswered.purpose : await askPurpose(valid);
    if (purpose === null) throw nothingSent();
    const part = purpose.kind === "part";
    const choice = valid.payment.mode === "paid" ? valid.payment.account : "";
    const paid = sentPayment.of(
      choice,
      paidWithOf(choice, cards.find(choice), valid.payment.mode === "paid" ? valid.payment.cardInstallments : undefined),
    );
    let done: Done;
    try {
      done =
        purpose.kind === "part" && valid.payment.mode === "paid"
          ? await payPart(purpose.titleId, valid, paid, valid.payment.paidOn)
          : await savePayment(valid, paid, typed, purpose.kind, purpose.kind === "part" ? null : purpose.monthSeen);
    } catch (error) {
      if (isFirstAnswerLost(error)) answerLost.current = true;
      if (!isLostAnswer(error)) salaryConfirmed.current = null;
      setUnanswered(mayHaveBeenSaved(error) ? { typed, purpose } : null);
      if (part || (isApiError(error) && error.code === SALARY_MONTH_CHANGED)) {
        void queryClient.invalidateQueries({ queryKey: employeePaymentKeys.all });
      }
      sentPayment.refused(error, choice, paid, cards.find(choice));
      if (isApiError(error) && error.code === "card_account_changed") form.setValue("paidAccount", null);
      if (isApiError(error) && (error.status === 404 || error.status === 409 || error.code === "category_kind_mismatch")) {
        void refreshPickers();
      }
      if (outcome.refusedAfterLeaving(error)) throw nothingSent();
      if (part && isApiError(error) && error.code === "conflict") {
        form.setError(FORM_ALERT_ERROR, { type: error.code, message: error.message });
        throw nothingSent();
      }
      if (isApiError(error) && error.code === PERIOD_CLOSED) {
        setClosed({
          month: errorMonth(error, PERIOD_CLOSED),
          onReferenceMonth: error.field === "reference_month",
          launchIn: currentMonthInBrasilia(),
        });
        form.setError(part ? "paidOn" : (CLOSED_DATE_FIELDS[error.field ?? ""] ?? FORM_ALERT_ERROR), {
          type: PERIOD_CLOSED,
          message: error.message,
        });
      }
      throw error;
    }
    answerLost.current = false;
    salaryConfirmed.current = null;
    setUnanswered(null);
    sentPayment.forget();
    if (outcome.signedOut()) return;
    const { alreadySaved, duplicate, text: doneText, path } = done;
    if (alreadySaved) notify.info(ALREADY_SAVED_MESSAGE);
    if (duplicate?.outcome === "warning") notify.info(doneText, { duration: LONG_TOAST_DURATION });
    else if (duplicate) notify.success(doneText, { duration: LONG_TOAST_DURATION });
    else if (!alreadySaved) notify.success(doneText);
    if (outcome.hasLeft()) return;
    const activeCompanyId = getActiveCompanyId();
    if (activeCompanyId && activeCompanyId !== companyId) {
      router.push(leavePath);
      return;
    }
    if (!context.another) {
      router.push(path);
      return;
    }
    const kept = form.getValues();
    const note = kept.notes.includes(writtenNote.current) ? writtenNote.current : "";
    announcement.current = [
      alreadySaved ? ALREADY_SAVED_MESSAGE : null,
      !alreadySaved || duplicate ? doneText : null,
      note ? EMPLOYEE_PAYMENT_FORM_TEXTS.clearedButNote : "Formulário limpo.",
    ]
      .filter(Boolean)
      .join(" ");
    carried.current = { note, month: kept.month, dueOn: kept.dueOn, paidOn: kept.paidOn };
    form.reset(defaultsOf(today, month, { ...kept, notes: note }));
    kindTouched.current = true;
    monthTouched.current = true;
    setSuggested(false);
    setEmployeeName(null);
  };

  const listHref = canReadPayments ? OPERATION_PATHS.employeePayments : undefined;
  const billHref = partSent && canReadTitles ? titleHref(partSent.titleId, "payable") : undefined;
  const earlierRecordHref = partSent ? billHref : listHref;

  const steps: StepDefinition<EmployeePaymentInput>[] = [
    {
      id: "o-pagamento",
      title: EMPLOYEE_PAYMENT_FORM_TEXTS.stepPayment,
      fields: ["employee", "kind", "days", "month", "amount"],
      render: () => (
        <PaymentStep
          form={form}
          suggestion={suggestion}
          moved={moved}
          movedFrom={movedFrom}
          onEmployee={(name) => {
            setEmployeeName(name);
            setSuggested(false);
          }}
          onKindTouched={() => {
            kindTouched.current = true;
            setSuggested(false);
          }}
          onKindChange={(kind) => {
            applyKindMonth(kind);
            if (whyItStays(kind)) dropNote(writtenNote.current);
          }}
          onMonthTouched={() => {
            monthTouched.current = true;
            setMoved("");
            setMovedFrom(null);
            dropCarriedNote();
          }}
          currentMonth={month}
        />
      ),
    },
    {
      id: "a-conta",
      title: EMPLOYEE_PAYMENT_FORM_TEXTS.stepTitle,
      fields: ["payment", "dueOn", "paidAccount", "cardInstallments", "paidOn", "category", "notes"],
      render: ({ goToStep }) => (
        <>
          <EarlierRecordActions
            href={earlierRecordHref}
            label={partSent ? SALARY_PART_TEXTS.openBill : "Ver pagamentos a funcionários"}
            onRegisterAsNew={() => {
              if (partSent) settlementKeyOf(partSent.titleId).renew();
              else renewKey();
              sentPayment.forget();
              if (cards.isGone(form.getValues("paidAccount"))) form.setValue("paidAccount", null);
              answerLost.current = false;
            }}
          />
          {closed ? (
            <ClosedMonthActions
              form={form}
              closed={closed}
              closeLink={closeLink}
              onLaunchNow={(refusedMonth) => launchNow(refusedMonth, closed.launchIn)}
            />
          ) : null}
          <TitleStep
            form={form}
            cards={cards}
            closeLink={closeLink}
            moved={moved}
            movedFrom={movedFrom}
            onDateChange={dropCarriedNote}
            onFixMonth={() => goToStep("o-pagamento", { focus: "month" })}
          />
        </>
      ),
    },
  ];

  return (
    <>
      <InfoNotice messages={blockers} />
      <p role="status" className="sr-only">
        {moved}
      </p>
      <StepForm
        form={form}
        steps={steps}
        mode="steps"
        formId={FORM_ID}
        draftVersion={DRAFT_VERSION}
        filledByForm={["kind", "month", "category", "paidAccount"]}
        submitLabel={EMPLOYEE_PAYMENT_FORM_TEXTS.submit}
        pendingLabel={EMPLOYEE_PAYMENT_FORM_TEXTS.pending}
        onSubmit={onSubmit}
        onCancel={() => router.push(leavePath)}
        apiErrors={API_ERRORS}
        submitDisabled={blockers.length > 0}
        another={{
          label: EMPLOYEE_PAYMENT_FORM_TEXTS.another,
          pendingLabel: EMPLOYEE_PAYMENT_FORM_TEXTS.pending,
          announcement: () => announcement.current,
        }}
      />
      {salaryQuestion.dialog}
      {partQuestion.dialog}
      {toLaunchQuestion.dialog}
    </>
  );
}

export function EmployeePaymentFormPage() {
  const canCreate = useCan("employee_payment:create");
  const canReadPayments = useCan("employee_payment:read");
  const companyId = useActiveCompany()?.company.id;
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader
        title={EMPLOYEE_PAYMENT_FORM_TEXTS.title}
        breadcrumb={
          <PageBreadcrumb
            trail={[
              { label: "Pagamentos a funcionários", href: canReadPayments ? OPERATION_PATHS.employeePayments : undefined },
            ]}
            current={EMPLOYEE_PAYMENT_FORM_TEXTS.breadcrumb}
          />
        }
      />
      <EmployeePaymentForm key={companyId} />
    </div>
  );
}
