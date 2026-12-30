import { z } from "zod";

import {
  moneySchema,
  optionalMoneySchema,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { formatMoney } from "@/lib/formatters";

import { paymentDateSchema } from "./payment-date";

export const SETTLEMENT_MESSAGES = {
  installment: "Escolha a parcela.",
  account: "Escolha a conta.",
  cardInstallments: "Informe de 1 a 99 parcelas.",
  accountOrCard: "Escolha a conta ou o cartão.",
  amount: "Informe o valor.",
  date: "Informe a data da baixa.",
  exceeds: (owed: number) => `O valor não pode passar do que falta: ${formatMoney(owed)}.`,
  netOut: "O valor que sai da conta precisa ser maior que zero.",
  netIn: "O valor que entra na conta precisa ser maior que zero.",
  reason: "Explique os juros, a multa ou o desconto.",
  reasonLong: "O motivo pode ter até 500 caracteres.",
};

export type SettlementFormInput = {
  installment: string | null;
  account: string | null;
  amount: NumberFieldValue;
  date: string;
  interest: NumberFieldValue;
  discount: NumberFieldValue;
  cardInstallments?: string;
  reason?: string;
};

export type SettlementFormValues = {
  installment: number;
  account: string;
  amount: number;
  date: string;
  interest: number;
  discount: number;
  cardInstallments?: number;
  reason?: string;
};

const amountSchema = moneySchema({ requiredMessage: SETTLEMENT_MESSAGES.amount });
const MAX_CARD_INSTALLMENTS = 99;

export type CardRules = { withCards?: boolean; isCreditCard?: (choice: string) => boolean };

export function cardInstallmentsOf(text: string | undefined): number | null {
  const count = /^\d{1,2}$/.test((text ?? "").trim()) ? Number(text) : 0;
  return count >= 1 && count <= MAX_CARD_INSTALLMENTS ? count : null;
}

const extraSchema = optionalMoneySchema({ positive: false });
const dateOfSettlement = paymentDateSchema(SETTLEMENT_MESSAGES.date);

export function settlementNet(amount: number, interest: number, discount: number): number {
  return amount + interest - discount;
}

export function settlementFormSchema({
  owedOf,
  direction,
  fixedNet = null,
  withCards = false,
  isCreditCard = () => false,
  asksReason = () => false,
}: {
  owedOf: (installment: number) => number | null;
  direction: "in" | "out";
  fixedNet?: { net: number; message: string } | null;
  withCards?: boolean;
  isCreditCard?: (choice: string) => boolean;
  asksReason?: (choice: string | null) => boolean;
}) {
  return z
    .object({
      installment: z.string().nullable(),
      account: z.string().nullable(),
      amount: z.custom<NumberFieldValue>(),
      date: z.string(),
      interest: z.custom<NumberFieldValue>(),
      discount: z.custom<NumberFieldValue>(),
      cardInstallments: z.string().optional(),
      reason: z.string().optional(),
    })
    .transform((values, context): SettlementFormValues => {
      let failed = false;
      const add = (path: keyof SettlementFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      const installment = values.installment === null ? null : Number(values.installment);
      if (installment === null) add("installment", SETTLEMENT_MESSAGES.installment);
      if (values.account === null) {
        add("account", withCards ? SETTLEMENT_MESSAGES.accountOrCard : SETTLEMENT_MESSAGES.account);
      }
      const amount = amountSchema.safeParse(values.amount);
      const interest = extraSchema.safeParse(values.interest);
      const discount = extraSchema.safeParse(values.discount);
      if (!interest.success) add("interest", interest.error.issues[0]?.message ?? "");
      if (!discount.success) add("discount", discount.error.issues[0]?.message ?? "");
      if (!amount.success) {
        add("amount", amount.error.issues[0]?.message ?? SETTLEMENT_MESSAGES.amount);
      } else {
        const owed = installment === null ? null : owedOf(installment);
        const net = settlementNet(
          amount.data,
          interest.success ? (interest.data ?? 0) : 0,
          discount.success ? (discount.data ?? 0) : 0,
        );
        if (owed !== null && amount.data > owed) add("amount", SETTLEMENT_MESSAGES.exceeds(owed));
        else if (interest.success && discount.success && fixedNet !== null && net !== fixedNet.net) {
          add("interest", fixedNet.message);
        } else if (interest.success && discount.success && net <= 0) {
          add("amount", direction === "in" ? SETTLEMENT_MESSAGES.netIn : SETTLEMENT_MESSAGES.netOut);
        }
      }
      const onCredit = values.account !== null && isCreditCard(values.account);
      const cardInstallments = onCredit ? cardInstallmentsOf(values.cardInstallments) : null;
      if (onCredit && cardInstallments === null) add("cardInstallments", SETTLEMENT_MESSAGES.cardInstallments);
      const date = dateOfSettlement.safeParse(values.date);
      if (!date.success) add("date", date.error.issues[0]?.message ?? SETTLEMENT_MESSAGES.date);
      const adjusted = (interest.success && (interest.data ?? 0) > 0) || (discount.success && (discount.data ?? 0) > 0);
      const reason = adjusted && asksReason(values.account) ? (values.reason ?? "").trim() : null;
      if (reason === "") add("reason", SETTLEMENT_MESSAGES.reason);
      else if (reason !== null && reason.length > 500) add("reason", SETTLEMENT_MESSAGES.reasonLong);
      if (failed || installment === null || !amount.success || !date.success) return z.NEVER;
      return {
        installment,
        account: values.account ?? "",
        amount: amount.data,
        date: date.data,
        interest: interest.success ? (interest.data ?? 0) : 0,
        discount: discount.success ? (discount.data ?? 0) : 0,
        ...(cardInstallments !== null ? { cardInstallments } : {}),
        ...(reason ? { reason } : {}),
      };
    });
}
