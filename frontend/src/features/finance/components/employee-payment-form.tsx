"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useQueryClient } from "@tanstack/react-query";
import { Info, Minus, Plus } from "lucide-react";
import { useRouter } from "next/navigation";
import { useEffect, useRef, useState, type ComponentProps, type Ref } from "react";
import { useForm, useWatch, type UseFormReturn } from "react-hook-form";

import { DateInput } from "@/components/shared/date-input";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FormField } from "@/components/shared/form-field";
import { Money } from "@/components/shared/formatted-values";
import { MoneyInput } from "@/components/shared/money-input";
import { MonthInput } from "@/components/shared/month-input";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PARTNERS_NO_PERMISSION, PartnerCombobox } from "@/components/shared/partner-combobox";
import { StepForm, type StepDefinition, type StepSubmitContext } from "@/components/shared/step-form";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { formatYearMonth } from "@/lib/month";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Textarea } from "@/components/ui/textarea";
import { useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { currentMonthInBrasilia, isYearMonth } from "@/lib/month";
import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { partnerKeys } from "@/lib/records/partners";
import { isCalendarDate } from "@/lib/validators";

import { useAccounts } from "../api/accounts";
import { CATEGORY_PAGE_SIZE, useCategories } from "../api/categories";
import { useEmploymentKind, useRegisterEmployeePayment, useScheduledSalaryLaunched } from "../api/employee-payments";
import { categoryKeys, financeAccountKeys } from "../api/keys";
import {
  EMPLOYEE_PAYMENT_KINDS,
  EMPLOYEE_PAYMENT_KIND_LABELS,
  halfDaysText,
  paymentTitleDescription,
  perDayAmount,
} from "../lib/employee-payments";
import { ACCOUNTS_NO_PERMISSION, CATEGORIES_NO_PERMISSION } from "../lib/labels";
import { OPERATION_PATHS, employeePaymentPath } from "../lib/paths";
import { usePoliteText } from "../lib/use-polite-text";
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
  cleared: "Pagamento registrado. Formulário limpo.",
  advanceHelp:
    "Cada vale é um pagamento. O salário que você registrar depois é o que foi pago naquele dia: o sistema não desconta nada.",
  monthHelp: "O mês a que o pagamento se refere: o salário de setembro pago em 05/10 é de 09/2026.",
  dailyMonthHelp: "O mês dos dias pagos. Dias de dois meses são dois pagamentos.",
  daysHelp: "Dias inteiros ou meios dias.",
  payment: "Como foi pago",
  toPay: "A pagar",
  paid: "Já foi pago",
  expenseHint: "Escolha uma categoria de despesa.",
  visibility: "Quem vê Contas a pagar vê este pagamento.",
  salaryCategory: "Salários",
};

const FORM_ID = "pagamento-a-funcionario";
const DRAFT_VERSION = 1;

const API_ERRORS: ApiErrorOptions<EmployeePaymentInput> = {
  codes: {
    partner_not_employee: "employee",
    category_kind_mismatch: "category",
    not_found: "alert",
    forbidden: "alert",
    conflict: "toast",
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
    paid_from: "paidAccount",
  },
};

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
    category: keep?.category ?? null,
    notes: "",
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

export function consequenceText(values: ConsequenceValues, accountName: string | null): string | null {
  const days = values.kind === "daily_wage" ? parseHalfDays(values.days ?? "") : null;
  if (values.payment === "paid") {
    if (typeof values.amount !== "number" || !accountName || !isCalendarDate(values.paidOn ?? "")) return null;
    return `A conta a pagar nasce já paga: saem ${formatMoney(values.amount)} da conta ${accountName} em ${formatCalendarDate(values.paidOn)}. ${EMPLOYEE_PAYMENT_FORM_TEXTS.visibility}`;
  }
  if (!values.kind || !isYearMonth(values.month) || !isCalendarDate(values.dueOn ?? "")) return null;
  const description = paymentTitleDescription(values.kind, values.month, days === null ? null : days / 2);
  return `A conta a pagar será descrita como «${description}» e vence em ${formatCalendarDate(values.dueOn)}. ${EMPLOYEE_PAYMENT_FORM_TEXTS.visibility}`;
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
      <Input
        {...props}
        ref={ref}
        inputMode="decimal"
        autoComplete="off"
        className="w-24 text-right tabular-nums"
        value={value}
        onChange={(event) => onChange(event.target.value.replace(/[^\d,.]/g, ""))}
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

function PaymentStep({
  form,
  suggestion,
  onEmployee,
  onKindTouched,
}: {
  form: PaymentForm;
  suggestion: string | null;
  onEmployee: (name: string | null) => void;
  onKindTouched: () => void;
}) {
  const kind = useWatch({ control: form.control, name: "kind" });
  const days = useWatch({ control: form.control, name: "days" });
  const amount = useWatch({ control: form.control, name: "amount" });
  const daily = kind === "daily_wage";
  const employeeId = useWatch({ control: form.control, name: "employee" });
  const monthValue = useWatch({ control: form.control, name: "month" });
  const launched = useScheduledSalaryLaunched(
    kind === "salary" ? (employeeId ?? null) : null,
    typeof monthValue === "string" ? monthValue : null,
  );
  const halves = daily ? parseHalfDays(days) : null;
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
          kind === "advance" ? EMPLOYEE_PAYMENT_FORM_TEXTS.advanceHelp : (suggestion ?? undefined)
        }
        render={({ field, controlProps }) => (
          <Select
            value={field.value ?? ""}
            onValueChange={(next) => {
              onKindTouched();
              field.onChange(next);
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
      <FormField
        control={form.control}
        name="month"
        label="Mês de referência"
        description={daily ? EMPLOYEE_PAYMENT_FORM_TEXTS.dailyMonthHelp : EMPLOYEE_PAYMENT_FORM_TEXTS.monthHelp}
        render={({ field, controlProps }) => (
          <MonthInput
            {...controlProps}
            ref={field.ref}
            name={field.name}
            value={field.value}
            onChange={field.onChange}
            onBlur={field.onBlur}
          />
        )}
      />
      {launched.data === true ? (
        <Alert variant="warning" role="status">
          <AlertDescription>{`Já existe um salário lançado para ${formatYearMonth(monthValue)}.`}</AlertDescription>
        </Alert>
      ) : null}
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

function TitleStep({ form }: { form: PaymentForm }) {
  const canReadAccounts = useCan("account:read");
  const values = useWatch({ control: form.control });
  const paid = values.payment === "paid";
  const accounts = useAccounts(undefined, { enabled: canReadAccounts && paid });
  const list = accounts.data?.data ?? [];
  const onlyAccount = accounts.data?.meta.total === 1 ? (list[0]?.id ?? null) : null;
  const account = list.find((each) => each.id === values.paidAccount) ?? null;
  const text = consequenceText(values, account?.name ?? null);
  const polite = usePoliteText(text ?? "");

  useEffect(() => {
    if (onlyAccount !== null && form.getValues("paidAccount") === null) form.setValue("paidAccount", onlyAccount);
  }, [onlyAccount, form]);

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
              label="Pago com a conta"
              render={({ field, controlProps }) => (
                <AccountSelect
                  {...controlProps}
                  ref={field.ref}
                  value={field.value}
                  onChange={(next) => field.onChange(next)}
                  onBlur={field.onBlur}
                />
              )}
            />
            <FormField
              control={form.control}
              name="paidOn"
              label="Data do pagamento"
              render={({ field, controlProps }) => (
                <DateInput
                  {...controlProps}
                  ref={field.ref}
                  name={field.name}
                  value={field.value}
                  onChange={(next) => field.onChange(next)}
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
            render={({ field, controlProps }) => (
              <DateInput
                {...controlProps}
                ref={field.ref}
                name={field.name}
                value={field.value}
                onChange={field.onChange}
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
              value={field.value}
              onChange={(next) => field.onChange(next)}
              onBlur={field.onBlur}
            />
          )}
        />
      </div>
      <FormField
        control={form.control}
        name="notes"
        label="Observações"
        optional
        description={`${values.notes?.length ?? 0}/${NOTES_MAX}`}
        render={({ field, controlProps }) => <Textarea {...controlProps} {...field} rows={2} />}
      />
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
  const router = useRouter();
  const queryClient = useQueryClient();
  const [today] = useState(() => todayInBrasilia());
  const [month] = useState(() => currentMonthInBrasilia());
  const form = useForm<EmployeePaymentInput, unknown, EmployeePaymentValues>({
    resolver: zodResolver(employeePaymentSchema()),
    mode: "onTouched",
    defaultValues: defaultsOf(today, month),
  });
  const register = useRegisterEmployeePayment();
  const canReadPartners = useCan("partner:read");
  const canReadCategories = useCan("category:read");
  const canReadAccounts = useCan("account:read");
  const canReadEmployees = useCan("employee:read");
  const employee = useWatch({ control: form.control, name: "employee" });
  const payment = useWatch({ control: form.control, name: "payment" });
  const employment = useEmploymentKind(employee, { enabled: canReadEmployees });
  const categories = useCategories(
    { page: 1, per_page: CATEGORY_PAGE_SIZE, kind: "expense" },
    { enabled: canReadCategories },
  );
  const kindTouched = useRef(false);
  const categoryDefaulted = useRef(false);
  const [employeeName, setEmployeeName] = useState<string | null>(null);
  const [suggested, setSuggested] = useState(false);
  const salaries =
    categories.data?.data.find((category) => category.name === EMPLOYEE_PAYMENT_FORM_TEXTS.salaryCategory) ?? null;

  useEffect(() => {
    if (kindTouched.current || employee === null || employment.isPending) return;
    const daily = employment.data === "day_laborer";
    form.setValue("kind", daily ? "daily_wage" : "salary");
    setSuggested(daily);
  }, [employee, employment.isPending, employment.data, form]);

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
    ]);

  const onSubmit = async (valid: EmployeePaymentValues, context: StepSubmitContext) => {
    if (blockers.length > 0) return;
    let id: string;
    try {
      const created = await register.mutateAsync({
        employee_id: valid.employee_id,
        kind: valid.kind,
        reference_month: valid.reference_month,
        amount: valid.amount,
        category_id: valid.category_id,
        ...(valid.days !== null ? { days: valid.days } : {}),
        ...(valid.notes ? { notes: valid.notes } : {}),
        ...(valid.payment.mode === "due"
          ? { due_on: valid.payment.dueOn }
          : { paid_from: { account_id: valid.payment.account, settled_on: valid.payment.paidOn } }),
      });
      id = created.id;
    } catch (error) {
      if (isApiError(error) && (error.status === 404 || error.status === 409 || error.code === "category_kind_mismatch")) {
        void refreshPickers();
      }
      throw error;
    }
    notify.success(EMPLOYEE_PAYMENT_FORM_TEXTS.done);
    if (!context.another) {
      router.push(employeePaymentPath(id));
      return;
    }
    const kept = form.getValues();
    form.reset(defaultsOf(today, month, kept));
    kindTouched.current = true;
    setSuggested(false);
    setEmployeeName(null);
  };

  const steps: StepDefinition<EmployeePaymentInput>[] = [
    {
      id: "o-pagamento",
      title: EMPLOYEE_PAYMENT_FORM_TEXTS.stepPayment,
      fields: ["employee", "kind", "days", "month", "amount"],
      render: () => (
        <PaymentStep
          form={form}
          suggestion={suggestion}
          onEmployee={(name) => {
            setEmployeeName(name);
            setSuggested(false);
          }}
          onKindTouched={() => {
            kindTouched.current = true;
            setSuggested(false);
          }}
        />
      ),
    },
    {
      id: "a-conta",
      title: EMPLOYEE_PAYMENT_FORM_TEXTS.stepTitle,
      fields: ["payment", "dueOn", "paidAccount", "paidOn", "category", "notes"],
      render: () => (
        <TitleStep form={form} />
      ),
    },
  ];

  return (
    <>
      <InfoNotice messages={blockers} />
      <StepForm
        form={form}
        steps={steps}
        mode="steps"
        formId={FORM_ID}
        draftVersion={DRAFT_VERSION}
        submitLabel={EMPLOYEE_PAYMENT_FORM_TEXTS.submit}
        pendingLabel={EMPLOYEE_PAYMENT_FORM_TEXTS.pending}
        onSubmit={onSubmit}
        onCancel={() => router.push(OPERATION_PATHS.employeePayments)}
        apiErrors={API_ERRORS}
        submitDisabled={blockers.length > 0}
        another={{
          label: EMPLOYEE_PAYMENT_FORM_TEXTS.another,
          pendingLabel: EMPLOYEE_PAYMENT_FORM_TEXTS.pending,
          announcement: EMPLOYEE_PAYMENT_FORM_TEXTS.cleared,
        }}
      />
    </>
  );
}

export function EmployeePaymentFormPage() {
  const canCreate = useCan("employee_payment:create");
  if (!canCreate) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-3xl">
      <PageHeader
        title={EMPLOYEE_PAYMENT_FORM_TEXTS.title}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: "Pagamentos a funcionários", href: OPERATION_PATHS.employeePayments }]}
            current={EMPLOYEE_PAYMENT_FORM_TEXTS.breadcrumb}
          />
        }
      />
      <EmployeePaymentForm />
    </div>
  );
}
