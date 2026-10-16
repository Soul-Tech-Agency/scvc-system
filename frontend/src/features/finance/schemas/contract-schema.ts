import { z } from "zod";

import { DATE_MESSAGES, QUANTITY_MESSAGES, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { PERIOD_RANGE_ERROR } from "@/lib/period";
import { formatQuantity } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import {
  CONTRACT_KINDS,
  CONTRACT_KIND_TEXTS,
  PAYMENT_MODALITIES,
  PRICINGS,
  type ContractKind,
  type PaymentModality,
  type Pricing,
} from "../lib/contracts";
import { priceIssue } from "./board-price-schema";

export const CONTRACT_MESSAGES = {
  kind: "Escolha o tipo de contrato.",
  partner: "Escolha o parceiro.",
  product: "Escolha o produto.",
  harvest: "Escolha a safra do contrato.",
  pricing: "Escolha como o preço será definido.",
  price: "Informe o preço por saca.",
  positive: "Informe um valor maior que zero.",
  premium: "Informe o adicional. Use R$ 0,00 se não houver.",
  modality: "Escolha como será o pagamento.",
  term: "Escolha o prazo: dias ou uma data.",
  days: "Informe os dias. Use 0 para o mesmo dia.",
  daysInvalid: "Use um número inteiro, de 0 em diante.",
  dueOn: "Informe a data de vencimento.",
  deliveryFrom: "Informe o início da entrega.",
  deliveryUntil: "Informe o fim da entrega.",
};

export const TERM_CHOICES = ["days", "date"] as const;
export type TermChoice = (typeof TERM_CHOICES)[number];

export const QUANTITY_UNITS = ["sc", "kg"] as const;
export type ContractQuantityUnit = (typeof QUANTITY_UNITS)[number];

const MAX_DAYS = 2_147_483_647;

export type ContractFormInput = {
  kind: ContractKind | null;
  partner: string | null;
  product: string | null;
  harvest: string | null;
  quantity: NumberFieldValue;
  unit: ContractQuantityUnit;
  pricing: Pricing | null;
  price: NumberFieldValue;
  premium: NumberFieldValue;
  modality: PaymentModality | null;
  term: TermChoice | null;
  days: string;
  dueOn: string;
  deliveryFrom: string;
  deliveryUntil: string;
  notes: string;
};

export type ContractFormValues = {
  kind: ContractKind;
  partner_id: string;
  product_id: string;
  harvest_id: string;
  quantity: number;
  pricing: Pricing;
  price_per_sack: number | null;
  premium: number | null;
  payment_modality: PaymentModality;
  payment_term_days: number | null;
  payment_due_on: string | null;
  delivery_from: string;
  delivery_until: string;
  notes: string | null;
};

export function minimumQuantityMessage(grams: number): string {
  return `Use pelo menos ${formatQuantity(grams, "sc")}: é o que já foi entregue, fixado ou ligado.`;
}

export function parseDays(text: string): number | null | "invalid" {
  const trimmed = text.trim();
  if (trimmed === "") return null;
  if (!/^\d+$/.test(trimmed)) return "invalid";
  const days = Number(trimmed);
  return days > MAX_DAYS ? "invalid" : days;
}

export function needsDays(modality: PaymentModality | null, term: TermChoice | null): boolean {
  return modality === "on_fixation" || (modality === "term" && term === "days");
}

export function needsPremium(kind: ContractKind | null, pricing: Pricing | null): boolean {
  return kind === "purchase" && pricing === "to_be_fixed";
}

export function contractFormSchema({ minQuantity = 0 }: { minQuantity?: number } = {}) {
  return z
    .object({
      kind: z.enum(CONTRACT_KINDS).nullable(),
      partner: z.string().nullable(),
      product: z.string().nullable(),
      harvest: z.string().nullable(),
      quantity: z.custom<NumberFieldValue>(),
      unit: z.enum(["sc", "kg"]),
      pricing: z.enum(PRICINGS).nullable(),
      price: z.custom<NumberFieldValue>(),
      premium: z.custom<NumberFieldValue>(),
      modality: z.enum(PAYMENT_MODALITIES).nullable(),
      term: z.enum(TERM_CHOICES).nullable(),
      days: z.string(),
      dueOn: z.string(),
      deliveryFrom: z.string(),
      deliveryUntil: z.string(),
      notes: z.string(),
    })
    .transform((values, context): ContractFormValues => {
      let failed = false;
      const add = (path: keyof ContractFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      const { kind, pricing, modality, term } = values;
      if (kind === null) add("kind", CONTRACT_MESSAGES.kind);
      if (values.partner === null) {
        add("partner", kind ? CONTRACT_KIND_TEXTS[kind].partnerChoice : CONTRACT_MESSAGES.partner);
      }
      if (values.product === null) add("product", CONTRACT_MESSAGES.product);
      if (values.harvest === null) add("harvest", CONTRACT_MESSAGES.harvest);
      const quantity = values.quantity;
      if (quantity === null) add("quantity", QUANTITY_MESSAGES.required);
      else if (isInvalidNumber(quantity)) add("quantity", quantity.invalid);
      else if (quantity <= 0) add("quantity", QUANTITY_MESSAGES.positive);
      else if (quantity < minQuantity) add("quantity", minimumQuantityMessage(minQuantity));
      if (pricing === null) add("pricing", CONTRACT_MESSAGES.pricing);
      if (pricing === "fixed") {
        const issue = priceIssue(values.price, CONTRACT_MESSAGES.price, CONTRACT_MESSAGES.positive);
        if (issue) add("price", issue);
      }
      if (needsPremium(kind, pricing)) {
        const premium = values.premium;
        if (premium === null) add("premium", CONTRACT_MESSAGES.premium);
        else if (isInvalidNumber(premium)) add("premium", premium.invalid);
      }
      if (modality === null || (modality === "on_fixation" && pricing === "fixed")) {
        add("modality", CONTRACT_MESSAGES.modality);
      }
      if (modality === "term" && term === null) add("term", CONTRACT_MESSAGES.term);
      const days = parseDays(values.days);
      if (needsDays(modality, term)) {
        if (days === null) add("days", CONTRACT_MESSAGES.days);
        else if (days === "invalid") add("days", CONTRACT_MESSAGES.daysInvalid);
      }
      const dueOn = values.dueOn.trim();
      const byDate = modality === "term" && term === "date";
      if (byDate) {
        if (dueOn === "") add("dueOn", CONTRACT_MESSAGES.dueOn);
        else if (!isCalendarDate(dueOn)) add("dueOn", DATE_MESSAGES.invalid);
      }
      const from = values.deliveryFrom.trim();
      const until = values.deliveryUntil.trim();
      if (from === "") add("deliveryFrom", CONTRACT_MESSAGES.deliveryFrom);
      else if (!isCalendarDate(from)) add("deliveryFrom", DATE_MESSAGES.invalid);
      if (until === "") add("deliveryUntil", CONTRACT_MESSAGES.deliveryUntil);
      else if (!isCalendarDate(until)) add("deliveryUntil", DATE_MESSAGES.invalid);
      else if (isCalendarDate(from) && until < from) add("deliveryUntil", PERIOD_RANGE_ERROR);
      if (failed || kind === null || pricing === null || modality === null || typeof quantity !== "number") {
        return z.NEVER;
      }
      const notes = values.notes.trim();
      return {
        kind,
        partner_id: values.partner ?? "",
        product_id: values.product ?? "",
        harvest_id: values.harvest ?? "",
        quantity,
        pricing,
        price_per_sack: pricing === "fixed" && typeof values.price === "number" ? values.price : null,
        premium: needsPremium(kind, pricing) && typeof values.premium === "number" ? values.premium : null,
        payment_modality: modality,
        payment_term_days: needsDays(modality, term) && typeof days === "number" ? days : null,
        payment_due_on: byDate ? dueOn : null,
        delivery_from: from,
        delivery_until: until,
        notes: notes === "" ? null : notes,
      };
    });
}
