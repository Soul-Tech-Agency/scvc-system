import { z } from "zod";

import {
  dateSchema,
  moneySchema,
  optionalMoneySchema,
  type NumberFieldValue,
} from "@/lib/form-schemas";
import { QUANTITY_TOO_LARGE_MESSAGE } from "@/lib/units";

import { companyPaysFor, parseMeasure } from "../lib/freight";
import {
  FREIGHT_METHODS,
  FREIGHT_TERMS,
  type FreightMethod,
  type FreightTerms,
} from "../lib/labels";

export const FREIGHT_MESSAGES = {
  carrier: "Escolha a transportadora.",
  terms: "Escolha a condição do frete.",
  payer: "Escolha quem paga o frete.",
  method: "Escolha a forma de cobrança.",
  rate: "Informe o valor.",
  measure: "Informe a medida.",
  measurePositive: "A medida deve ser maior que zero.",
  measureDecimals: "Use até 3 casas decimais.",
  dueOn: "Informe o vencimento.",
};

export const PAYER_OPTIONS = ["company", "other"] as const;
export type Payer = (typeof PAYER_OPTIONS)[number];

export type FreightFormInput = {
  ticket: string | null;
  ticketDirection: string | null;
  carrier: string | null;
  terms: FreightTerms | null;
  payer: Payer | null;
  method: FreightMethod | null;
  rate: NumberFieldValue;
  measure: string;
  dueOn: string;
  informedValue: NumberFieldValue;
};

export type FreightPaymentValue = {
  method: FreightMethod;
  rate: number;
  measure: string | null;
  due_on: string;
};

export type FreightFormValues = {
  ticket: string | null;
  carrier: string;
  terms: FreightTerms;
  companyPays: boolean;
  payment: FreightPaymentValue | null;
  informedValue: number | null;
};

const rateSchema = moneySchema({ requiredMessage: FREIGHT_MESSAGES.rate });
const informedSchema = optionalMoneySchema();
const dueOnSchema = dateSchema({ requiredMessage: FREIGHT_MESSAGES.dueOn });

export function payerOf(values: Pick<FreightFormInput, "ticketDirection" | "terms" | "payer">): boolean | null {
  if (values.ticketDirection && values.terms) return companyPaysFor(values.ticketDirection, values.terms);
  if (values.payer === null) return null;
  return values.payer === "company";
}

export function measureIssue(text: string): string | null {
  const measure = parseMeasure(text);
  switch (measure.status) {
    case "ok":
      return null;
    case "empty":
    case "invalid":
      return FREIGHT_MESSAGES.measure;
    case "zero":
      return FREIGHT_MESSAGES.measurePositive;
    case "too-many-decimals":
      return FREIGHT_MESSAGES.measureDecimals;
    case "too-large":
      return QUANTITY_TOO_LARGE_MESSAGE;
  }
}

export function freightFormSchema({ paymentLocked = false }: { paymentLocked?: boolean } = {}) {
  return z
    .object({
      ticket: z.string().nullable(),
      ticketDirection: z.string().nullable(),
      carrier: z.string().nullable(),
      terms: z.enum(FREIGHT_TERMS).nullable(),
      payer: z.enum(["company", "other"]).nullable(),
      method: z.enum(FREIGHT_METHODS).nullable(),
      rate: z.custom<NumberFieldValue>(),
      measure: z.string(),
      dueOn: z.string(),
      informedValue: z.custom<NumberFieldValue>(),
    })
    .transform((values, context): FreightFormValues => {
      let failed = false;
      const add = (path: keyof FreightFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      if (!paymentLocked && values.carrier === null) add("carrier", FREIGHT_MESSAGES.carrier);
      if (values.terms === null) add("terms", FREIGHT_MESSAGES.terms);
      const companyPays = payerOf(values);
      if (companyPays === null && !values.ticketDirection) add("payer", FREIGHT_MESSAGES.payer);
      let payment: FreightPaymentValue | null = null;
      let informedValue: number | null = null;
      if (companyPays === true && !paymentLocked) {
        if (values.method === null) add("method", FREIGHT_MESSAGES.method);
        const rate = rateSchema.safeParse(values.rate);
        if (!rate.success) add("rate", rate.error.issues[0]?.message ?? FREIGHT_MESSAGES.rate);
        const measured = values.method !== null && values.method !== "fixed";
        const measureMessage = measured ? measureIssue(values.measure) : null;
        if (measureMessage) add("measure", measureMessage);
        const due = dueOnSchema.safeParse(values.dueOn);
        if (!due.success) add("dueOn", due.error.issues[0]?.message ?? FREIGHT_MESSAGES.dueOn);
        const measure = parseMeasure(values.measure);
        if (values.method !== null && rate.success && due.success) {
          payment = {
            method: values.method,
            rate: rate.data,
            measure: measured && measure.status === "ok" ? measure.decimal : null,
            due_on: due.data,
          };
        }
      }
      if (companyPays === false) {
        const informed = informedSchema.safeParse(values.informedValue);
        if (!informed.success) add("informedValue", informed.error.issues[0]?.message ?? "");
        else informedValue = informed.data;
      }
      if (failed || values.terms === null || companyPays === null) return z.NEVER;
      return {
        ticket: values.ticket,
        carrier: values.carrier ?? "",
        terms: values.terms,
        companyPays,
        payment,
        informedValue,
      };
    });
}
