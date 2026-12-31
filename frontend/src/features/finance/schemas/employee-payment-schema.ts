import { z } from "zod";

import { DATE_MESSAGES, MONEY_MESSAGES, dateSchema, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { MONTH_MESSAGES, isYearMonth } from "@/lib/month";

import { isEmployeePaymentKind, type EmployeePaymentKind } from "../lib/employee-payments";
import { paymentDateSchema } from "./payment-date";
import { SETTLEMENT_MESSAGES, cardInstallmentsOf, type CardRules } from "./settlement-schema";

export const EMPLOYEE_PAYMENT_MESSAGES = {
  employee: "Escolha o funcionário.",
  kind: "Escolha o tipo.",
  days: "Informe os dias pagos.",
  halves: "Use dias inteiros ou meios dias, como 4 ou 4,5.",
  daysRange: "Use de 0,5 a 31 dias.",
  dueOn: "Informe o vencimento.",
  account: "Escolha a conta.",
  paidOn: "Informe a data do pagamento.",
  category: "Escolha a categoria.",
  notes: "Use no máximo 200 caracteres.",
};

export const NOTES_MAX = 200;
export const MAX_HALF_DAYS = 62;

export const PAID_MODES = ["due", "paid"] as const;
export type PaidMode = (typeof PAID_MODES)[number];

export type EmployeePaymentInput = {
  employee: string | null;
  kind: string | null;
  days: string;
  month: string;
  amount: NumberFieldValue;
  payment: PaidMode;
  dueOn: string;
  paidAccount: string | null;
  paidOn: string;
  cardInstallments?: string;
  category: string | null;
  notes: string;
};

export type EmployeePaymentValues = {
  employee_id: string;
  kind: EmployeePaymentKind;
  days: number | null;
  reference_month: string;
  amount: number;
  payment: { mode: "due"; dueOn: string } | { mode: "paid"; account: string; paidOn: string; cardInstallments?: number };
  category_id: string;
  notes: string | null;
};

export function parseHalfDays(text: string): number | null {
  const match = /^(\d{1,3})(?:[,.](\d+))?$/.exec(text.trim());
  if (!match) return null;
  const whole = Number(match[1]);
  const fraction = match[2] ?? "";
  if (/^0*$/.test(fraction)) return whole * 2;
  if (/^50*$/.test(fraction)) return whole * 2 + 1;
  return null;
}

export function daysIssue(text: string): string | null {
  if (text.trim() === "") return EMPLOYEE_PAYMENT_MESSAGES.days;
  const halves = parseHalfDays(text);
  if (halves === null) return EMPLOYEE_PAYMENT_MESSAGES.halves;
  if (halves < 1 || halves > MAX_HALF_DAYS) return EMPLOYEE_PAYMENT_MESSAGES.daysRange;
  return null;
}

const dueDate = dateSchema({ requiredMessage: EMPLOYEE_PAYMENT_MESSAGES.dueOn });
const paidDate = paymentDateSchema(EMPLOYEE_PAYMENT_MESSAGES.paidOn);

export function employeePaymentSchema({ withCards = false, isCreditCard = () => false }: CardRules = {}) {
  return z
    .object({
      employee: z.string().nullable(),
      kind: z.string().nullable(),
      days: z.string(),
      month: z.string(),
      amount: z.custom<NumberFieldValue>(),
      payment: z.enum(PAID_MODES),
      dueOn: z.string(),
      paidAccount: z.string().nullable(),
      paidOn: z.string(),
      cardInstallments: z.string().optional(),
      category: z.string().nullable(),
      notes: z.string(),
    })
    .transform((values, context): EmployeePaymentValues => {
      let failed = false;
      const add = (path: string, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values });
      };
      if (values.employee === null) add("employee", EMPLOYEE_PAYMENT_MESSAGES.employee);
      const kind = isEmployeePaymentKind(values.kind) ? values.kind : null;
      if (kind === null) add("kind", EMPLOYEE_PAYMENT_MESSAGES.kind);
      let halves: number | null = null;
      if (kind === "daily_wage") {
        const issue = daysIssue(values.days);
        if (issue) add("days", issue);
        else halves = parseHalfDays(values.days);
      }
      if (values.month.trim() === "") add("month", MONTH_MESSAGES.required);
      else if (!isYearMonth(values.month)) add("month", MONTH_MESSAGES.invalid);
      const amount = values.amount;
      if (amount === null) add("amount", MONEY_MESSAGES.positive);
      else if (isInvalidNumber(amount)) add("amount", amount.invalid);
      else if (amount <= 0) add("amount", MONEY_MESSAGES.positive);
      let payment: EmployeePaymentValues["payment"] | null = null;
      if (values.payment === "due") {
        const due = dueDate.safeParse(values.dueOn);
        if (!due.success) add("dueOn", due.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
        else payment = { mode: "due", dueOn: due.data };
      } else {
        if (values.paidAccount === null) {
          add("paidAccount", withCards ? SETTLEMENT_MESSAGES.accountOrCard : EMPLOYEE_PAYMENT_MESSAGES.account);
        }
        const onCredit = values.paidAccount !== null && isCreditCard(values.paidAccount);
        const cardInstallments = onCredit ? cardInstallmentsOf(values.cardInstallments) : null;
        if (onCredit && cardInstallments === null) add("cardInstallments", SETTLEMENT_MESSAGES.cardInstallments);
        const paidOn = paidDate.safeParse(values.paidOn);
        if (!paidOn.success) add("paidOn", paidOn.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
        else {
          payment = {
            mode: "paid",
            account: values.paidAccount ?? "",
            paidOn: paidOn.data,
            ...(cardInstallments === null ? {} : { cardInstallments }),
          };
        }
      }
      if (values.category === null) add("category", EMPLOYEE_PAYMENT_MESSAGES.category);
      if (values.notes.length > NOTES_MAX) add("notes", EMPLOYEE_PAYMENT_MESSAGES.notes);
      if (failed || kind === null || payment === null || typeof amount !== "number") return z.NEVER;
      const notes = values.notes.trim();
      return {
        employee_id: values.employee ?? "",
        kind,
        days: halves === null ? null : halves / 2,
        reference_month: values.month,
        amount,
        payment,
        category_id: values.category ?? "",
        notes: notes === "" ? null : notes,
      };
    });
}
