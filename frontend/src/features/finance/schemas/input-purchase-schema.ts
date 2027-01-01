import { z } from "zod";

import {
  DATE_MESSAGES,
  QUANTITY_MESSAGES,
  dateSchema,
  isInvalidNumber,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import type { QuantityUnit } from "@/lib/units";

import type { InstallmentInput } from "../lib/installments";
import {
  INSTALLMENTS_ROOT,
  installmentIssues,
  installmentValues,
  type InstallmentValue,
} from "./installments-schema";
import { paymentDateSchema } from "./payment-date";
import { SETTLEMENT_MESSAGES, cardInstallmentsOf, type CardRules } from "./settlement-schema";

export const INPUT_PURCHASE_MESSAGES = {
  supplier: "Escolha o fornecedor.",
  date: "Informe a data da compra.",
  future: "A data não pode ser no futuro.",
  category: "Escolha a categoria.",
  product: "Escolha o produto.",
  cost: "Informe o custo. Use R$ 0,00 se não houver.",
  total: "O total da compra precisa ser maior que zero.",
  account: "Escolha a conta.",
  paidOn: "Informe a data do pagamento.",
  freightValue: "Informe o valor do frete.",
  freightPositive: "O valor do frete deve ser maior que zero.",
  freightCarrier: "Escolha a transportadora.",
  freightDueOn: "Informe o vencimento do frete.",
  arrival: "Informe se o insumo já chegou.",
};

export const ARRIVALS = ["arrived", "waiting"] as const;
export type Arrival = (typeof ARRIVALS)[number];

export const PAYMENT_MODES = ["installments", "paid"] as const;
export type PaymentMode = (typeof PAYMENT_MODES)[number];

export const FREIGHT_MODES = ["none", "note", "carrier"] as const;
export type FreightMode = (typeof FREIGHT_MODES)[number];

export type InputPurchaseItemInput = {
  product: string | null;
  unit: QuantityUnit | null;
  packageGrams?: number | null;
  quantity: NumberFieldValue;
  fromPackages?: boolean;
  cost: NumberFieldValue;
  fromRequest?: boolean;
  noteItem?: number;
};

export type InputPurchaseFormInput = {
  supplier: string | null;
  date: string;
  invoice: string;
  category: string | null;
  arrival?: Arrival | null;
  items: InputPurchaseItemInput[];
  freight: FreightMode;
  freightValue: NumberFieldValue;
  freightCarrier: string | null;
  freightDueOn: string;
  payment: PaymentMode;
  installments: InstallmentInput[];
  paidAccount: string | null;
  paidOn: string;
  cardInstallments?: string;
};

export type InputPurchaseItemValue = { product_id: string; quantity: number; cost: number };

export type InputPurchaseFormValues = {
  supplier: string;
  date: string;
  invoice: string | null;
  category: string;
  awaitsDelivery?: boolean;
  items: InputPurchaseItemValue[];
  freight?: { value: number; carrier_id?: string; due_on?: string };
  payment:
    | { mode: "installments"; installments: InstallmentValue[] }
    | { mode: "paid"; account: string; paidOn: string; cardInstallments?: number };
};

export function itemsTotal(items: readonly InputPurchaseItemInput[]): number {
  return items.reduce(
    (sum, item) => sum + (typeof item.cost === "number" && !isInvalidNumber(item.cost) ? item.cost : 0),
    0,
  );
}

export function supplierTotal({
  items,
  freight,
  freightValue,
}: Pick<InputPurchaseFormInput, "items" | "freight" | "freightValue">): number {
  return itemsTotal(items) + (freight === "note" && typeof freightValue === "number" ? freightValue : 0);
}

const purchaseDate = dateSchema({ requiredMessage: INPUT_PURCHASE_MESSAGES.date });
const freightDate = dateSchema({ requiredMessage: INPUT_PURCHASE_MESSAGES.freightDueOn });
const paymentDate = paymentDateSchema(INPUT_PURCHASE_MESSAGES.paidOn);

function numberIssue(value: NumberFieldValue, required: string, positive: string | null): string | null {
  if (value === null) return required;
  if (isInvalidNumber(value)) return value.invalid;
  if (value < 0 || (positive !== null && value === 0)) return positive ?? required;
  return null;
}

export function inputPurchaseFormSchema(
  today: string,
  {
    withCards = false,
    isCreditCard = () => false,
    asksArrival = false,
  }: CardRules & { asksArrival?: boolean } = {},
) {
  return z
    .object({
      supplier: z.string().nullable(),
      date: z.string(),
      invoice: z.string(),
      category: z.string().nullable(),
      arrival: z.enum(ARRIVALS).nullish(),
      items: z.array(z.custom<InputPurchaseItemInput>()),
      freight: z.enum(FREIGHT_MODES),
      freightValue: z.custom<NumberFieldValue>(),
      freightCarrier: z.string().nullable(),
      freightDueOn: z.string(),
      payment: z.enum(PAYMENT_MODES),
      installments: z.array(z.custom<InstallmentInput>()),
      paidAccount: z.string().nullable(),
      paidOn: z.string(),
      cardInstallments: z.string().optional(),
    })
    .transform((values, context): InputPurchaseFormValues => {
      let failed = false;
      const add = (path: (string | number)[], message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path, input: values });
      };
      if (values.supplier === null) add(["supplier"], INPUT_PURCHASE_MESSAGES.supplier);
      const date = purchaseDate.safeParse(values.date);
      if (!date.success) add(["date"], date.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
      else if (date.data > today) add(["date"], INPUT_PURCHASE_MESSAGES.future);
      if (values.category === null) add(["category"], INPUT_PURCHASE_MESSAGES.category);
      if (asksArrival && !values.arrival) add(["arrival"], INPUT_PURCHASE_MESSAGES.arrival);
      values.items.forEach((item, index) => {
        if (item.product === null) add(["items", index, "product"], INPUT_PURCHASE_MESSAGES.product);
        const quantity = numberIssue(item.quantity, QUANTITY_MESSAGES.required, QUANTITY_MESSAGES.positive);
        if (quantity) add(["items", index, "quantity"], quantity);
        const cost = numberIssue(item.cost, INPUT_PURCHASE_MESSAGES.cost, null);
        if (cost) add(["items", index, "cost"], cost);
      });
      if (itemsTotal(values.items) <= 0) add(["items", INSTALLMENTS_ROOT], INPUT_PURCHASE_MESSAGES.total);
      let freight: InputPurchaseFormValues["freight"];
      if (values.freight !== "none") {
        const { freightValue, freightPositive } = INPUT_PURCHASE_MESSAGES;
        const value = numberIssue(values.freightValue, freightValue, freightPositive);
        if (value) add(["freightValue"], value);
        freight = { value: typeof values.freightValue === "number" ? values.freightValue : 0 };
      }
      if (freight && values.freight === "carrier") {
        if (values.freightCarrier === null) add(["freightCarrier"], INPUT_PURCHASE_MESSAGES.freightCarrier);
        const dueOn = freightDate.safeParse(values.freightDueOn);
        if (!dueOn.success) add(["freightDueOn"], dueOn.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
        else freight = { ...freight, carrier_id: values.freightCarrier ?? "", due_on: dueOn.data };
      }
      const total = supplierTotal(values);
      let payment: InputPurchaseFormValues["payment"] | null = null;
      if (values.payment === "installments") {
        for (const issue of installmentIssues(values.installments, total > 0 ? total : null)) {
          add(["installments", ...issue.path], issue.message);
        }
        payment = { mode: "installments", installments: installmentValues(values.installments) };
      } else {
        if (values.paidAccount === null) {
          add(["paidAccount"], withCards ? SETTLEMENT_MESSAGES.accountOrCard : INPUT_PURCHASE_MESSAGES.account);
        }
        const onCredit = values.paidAccount !== null && isCreditCard(values.paidAccount);
        const cardInstallments = onCredit ? cardInstallmentsOf(values.cardInstallments) : null;
        if (onCredit && cardInstallments === null) add(["cardInstallments"], SETTLEMENT_MESSAGES.cardInstallments);
        const paidOn = paymentDate.safeParse(values.paidOn);
        if (!paidOn.success) add(["paidOn"], paidOn.error.issues[0]?.message ?? DATE_MESSAGES.invalid);
        else {
          payment = {
            mode: "paid",
            account: values.paidAccount ?? "",
            paidOn: paidOn.data,
            ...(cardInstallments === null ? {} : { cardInstallments }),
          };
        }
      }
      if (failed || !date.success || payment === null) return z.NEVER;
      const invoice = values.invoice.trim();
      return {
        supplier: values.supplier ?? "",
        date: date.data,
        invoice: invoice === "" ? null : invoice,
        category: values.category ?? "",
        ...(asksArrival ? { awaitsDelivery: values.arrival === "waiting" } : {}),
        items: values.items.map((item) => ({
          product_id: item.product ?? "",
          quantity: typeof item.quantity === "number" ? item.quantity : 0,
          cost: typeof item.cost === "number" ? item.cost : 0,
        })),
        ...(freight ? { freight } : {}),
        payment,
      };
    });
}
