import { z } from "zod";

import {
  DATE_MESSAGES,
  QUANTITY_MESSAGES,
  isInvalidNumber,
  type NumberFieldValue,
  type PercentFieldValue,
} from "@/lib/form-schemas";
import { PERCENT_MESSAGES, isRateInRange, rateFromHundredths, rateHundredths } from "@/lib/percent";
import { PERIOD_RANGE_ERROR } from "@/lib/period";
import { formatQuantity } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import type { BrokerageBody, QualityItemBody } from "../api/contracts";
import { RATE_KINDS, type RateKind, type RateTerms } from "../lib/brokerage";
import {
  CONTRACT_KINDS,
  CONTRACT_KIND_TEXTS,
  PAYMENT_MODALITIES,
  PRICINGS,
  type ContractKind,
  type ContractPricing,
  type PaymentModality,
  type Pricing,
} from "../lib/contracts";
import { CONTRACT_BASES, LOAD_PRICES, type ContractBasis, type LoadPrice } from "../lib/contracts-by-value";
import { TEXT_TOO_LONG, isTooLong } from "../lib/text-limits";
import { priceIssue } from "./board-price-schema";
import { qualityItemsBody, qualityRowSchema, qualityRowsIssues, type QualityRowInput } from "./quality-items-schema";

export const NUMBER_MAX_LENGTH = 30;

export const CONTRACT_NUMBER_MESSAGES = {
  required: "Informe o número do contrato.",
  tooLong: "Use no máximo 30 caracteres.",
  invalid: "O número tem caracteres inválidos.",
};

export const BROKER_MESSAGES = {
  broker: "Escolha o corretor.",
  rateKind: "Escolha como a comissão é calculada.",
  rate: "Informe a comissão do corretor.",
  positive: "Informe um valor maior que zero.",
  percent: PERCENT_MESSAGES.range,
};

const CONTROL_CHARACTER = /[\u0000-\u001f\u007f-\u009f]/;

export function contractNumberIssue(text: string, { required }: { required: boolean }): string | null {
  const trimmed = text.trim();
  if (trimmed === "") return required ? CONTRACT_NUMBER_MESSAGES.required : null;
  if (trimmed.length > NUMBER_MAX_LENGTH) return CONTRACT_NUMBER_MESSAGES.tooLong;
  if (CONTROL_CHARACTER.test(trimmed)) return CONTRACT_NUMBER_MESSAGES.invalid;
  return null;
}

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
  value: "Informe o valor do contrato.",
  valueBelowDelivered: "O valor não pode ficar abaixo do que já foi entregue.",
  loadPrice: "Escolha o preço de cada carga.",
};

export const TERM_CHOICES = ["days", "date"] as const;
export type TermChoice = (typeof TERM_CHOICES)[number];

export const QUANTITY_UNITS = ["sc", "kg"] as const;
export type ContractQuantityUnit = (typeof QUANTITY_UNITS)[number];

const MAX_DAYS = 2_147_483_647;

export type ContractFormInput = {
  kind: ContractKind | null;
  number: string;
  numberTouched: boolean;
  numberSuggestion: string;
  partner: string | null;
  product: string | null;
  harvest: string | null;
  basis: ContractBasis;
  quantity: NumberFieldValue;
  unit: ContractQuantityUnit;
  agreedValue: NumberFieldValue;
  loadPrice: LoadPrice | null;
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
  broker: string | null;
  rateKind: RateKind;
  ratePerSack: NumberFieldValue;
  ratePercent: PercentFieldValue;
  rateFixed: NumberFieldValue;
  brokerDueOn: string;
  brokerBase: "gross" | "net";
  qualityItems: QualityRowInput[];
  qualityTouched: boolean;
  barter: string[];
  buyers: string[];
};

export type BrokerageValues = { broker_id: string; rate: RateTerms; due_on: string | null; on_net?: boolean };

export type ContractFormValues = {
  kind: ContractKind;
  number: string | null;
  numberTouched: boolean;
  numberSuggestion: string;
  partner_id: string;
  product_id: string;
  harvest_id: string;
  quantity: number | null;
  agreed_value: number | null;
  pricing: ContractPricing;
  price_per_sack: number | null;
  premium: number | null;
  payment_modality: PaymentModality;
  payment_term_days: number | null;
  payment_due_on: string | null;
  delivery_from: string;
  delivery_until: string;
  notes: string | null;
  brokerage: BrokerageValues | null;
  quality_items: QualityItemBody[] | null;
  qualityTouched: boolean;
  barter_ids: string[] | null;
  additional_buyer_ids: string[] | null;
};

export function brokerageBody(values: BrokerageValues): BrokerageBody {
  const rate = values.rate;
  const value = rate.kind === "percentage" ? rate.percent : rate.cents;
  return {
    broker_id: values.broker_id,
    rate: { kind: rate.kind, value },
    ...(values.on_net ? { on_net: true } : {}),
    ...(values.due_on ? { due_on: values.due_on } : {}),
  };
}

function rateIssue(
  values: Pick<ContractFormInput, "rateKind" | "ratePerSack" | "ratePercent" | "rateFixed">,
): { path: "ratePerSack" | "ratePercent" | "rateFixed"; message: string } | null {
  if (values.rateKind === "percentage") {
    const percent = values.ratePercent;
    if (percent === null) return { path: "ratePercent", message: BROKER_MESSAGES.rate };
    if (isInvalidNumber(percent)) return { path: "ratePercent", message: BROKER_MESSAGES.percent };
    const hundredths = rateHundredths(percent);
    if (hundredths === null || !isRateInRange(hundredths)) return { path: "ratePercent", message: BROKER_MESSAGES.percent };
    return null;
  }
  const path = values.rateKind === "fixed" ? "rateFixed" : "ratePerSack";
  const issue = priceIssue(values[path], BROKER_MESSAGES.rate, BROKER_MESSAGES.positive);
  return issue ? { path, message: issue } : null;
}

function rateOf(values: Pick<ContractFormInput, "rateKind" | "ratePerSack" | "ratePercent" | "rateFixed">): RateTerms | null {
  if (values.rateKind === "percentage") {
    const hundredths = typeof values.ratePercent === "string" ? rateHundredths(values.ratePercent) : null;
    return hundredths === null ? null : { kind: "percentage", percent: rateFromHundredths(hundredths) };
  }
  const cents = values.rateKind === "fixed" ? values.rateFixed : values.ratePerSack;
  if (typeof cents !== "number") return null;
  return values.rateKind === "fixed" ? { kind: "fixed", cents } : { kind: "per_sack", cents };
}

export function rateTermsOfForm(
  values: Partial<Pick<ContractFormInput, "rateKind" | "ratePerSack" | "ratePercent" | "rateFixed">>,
): RateTerms | null {
  if (!values.rateKind) return null;
  const input = {
    rateKind: values.rateKind,
    ratePerSack: values.ratePerSack ?? null,
    ratePercent: values.ratePercent ?? null,
    rateFixed: values.rateFixed ?? null,
  };
  return rateIssue(input) ? null : rateOf(input);
}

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

export function needsPremium(kind: ContractKind | null, pricing: ContractPricing | null): boolean {
  return pricing === "board_price" || (kind === "purchase" && pricing === "to_be_fixed");
}

export function pricingOf(
  values: Partial<Pick<ContractFormInput, "kind" | "basis" | "pricing" | "loadPrice">>,
): ContractPricing | null {
  if (values.basis !== "value") return values.pricing ?? null;
  if (values.loadPrice !== "board_price") return values.loadPrice ?? null;
  return values.kind === "purchase" ? "to_be_fixed" : "board_price";
}

export function contractFormSchema({
  minQuantity = 0,
  minValue = 0,
  numberRequired = false,
}: { minQuantity?: number; minValue?: number; numberRequired?: boolean } = {}) {
  return z
    .object({
      kind: z.enum(CONTRACT_KINDS).nullable(),
      number: z.string(),
      numberTouched: z.boolean(),
      numberSuggestion: z.string(),
      partner: z.string().nullable(),
      product: z.string().nullable(),
      harvest: z.string().nullable(),
      basis: z.enum(CONTRACT_BASES),
      quantity: z.custom<NumberFieldValue>(),
      unit: z.enum(["sc", "kg"]),
      agreedValue: z.custom<NumberFieldValue>(),
      loadPrice: z.enum(LOAD_PRICES).nullable(),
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
      broker: z.string().nullable(),
      rateKind: z.enum(RATE_KINDS),
      ratePerSack: z.custom<NumberFieldValue>(),
      ratePercent: z.custom<PercentFieldValue>(),
      rateFixed: z.custom<NumberFieldValue>(),
      brokerDueOn: z.string(),
      brokerBase: z.enum(["gross", "net"]),
      qualityItems: z.array(qualityRowSchema),
      qualityTouched: z.boolean(),
      barter: z.array(z.string()),
      buyers: z.array(z.string()),
    })
    .transform((values, context): ContractFormValues => {
      let failed = false;
      const add = (path: keyof ContractFormInput, message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path: [path], input: values[path] });
      };
      const { kind, modality, term } = values;
      const byValue = values.basis === "value";
      const pricing = pricingOf(values);
      if (kind === null) add("kind", CONTRACT_MESSAGES.kind);
      const numberIssue = contractNumberIssue(values.number, { required: numberRequired });
      if (numberIssue) add("number", numberIssue);
      if (values.partner === null) {
        add("partner", kind ? CONTRACT_KIND_TEXTS[kind].partnerChoice : CONTRACT_MESSAGES.partner);
      }
      if (values.product === null) add("product", CONTRACT_MESSAGES.product);
      if (values.harvest === null) add("harvest", CONTRACT_MESSAGES.harvest);
      const { quantity, agreedValue } = values;
      if (byValue) {
        const issue = priceIssue(agreedValue, CONTRACT_MESSAGES.value, CONTRACT_MESSAGES.positive);
        if (issue) add("agreedValue", issue);
        else if (typeof agreedValue === "number" && agreedValue < minValue) {
          add("agreedValue", CONTRACT_MESSAGES.valueBelowDelivered);
        }
      } else if (quantity === null) add("quantity", QUANTITY_MESSAGES.required);
      else if (isInvalidNumber(quantity)) add("quantity", quantity.invalid);
      else if (quantity <= 0) add("quantity", QUANTITY_MESSAGES.positive);
      else if (quantity < minQuantity) add("quantity", minimumQuantityMessage(minQuantity));
      if (pricing === null) {
        if (byValue) add("loadPrice", CONTRACT_MESSAGES.loadPrice);
        else add("pricing", CONTRACT_MESSAGES.pricing);
      }
      if (pricing === "fixed") {
        const issue = priceIssue(values.price, CONTRACT_MESSAGES.price, CONTRACT_MESSAGES.positive);
        if (issue) add("price", issue);
      }
      if (needsPremium(kind, pricing)) {
        const premium = values.premium;
        if (premium === null) add("premium", CONTRACT_MESSAGES.premium);
        else if (isInvalidNumber(premium)) add("premium", premium.invalid);
      }
      if (modality === null || (modality === "on_fixation" && (byValue || pricing === "fixed"))) {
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
      const brokerDueOn = values.brokerDueOn.trim();
      const rateTyped =
        values.ratePerSack !== null || values.ratePercent !== null || values.rateFixed !== null || brokerDueOn !== "";
      let brokerage: BrokerageValues | null = null;
      if (values.broker === null) {
        if (rateTyped) add("broker", BROKER_MESSAGES.broker);
      } else {
        const issue = rateIssue(values);
        if (issue) add(issue.path, issue.message);
        if (brokerDueOn !== "" && !isCalendarDate(brokerDueOn)) add("brokerDueOn", DATE_MESSAGES.invalid);
        const rate = rateOf(values);
        const onNet = values.kind === "purchase" && values.rateKind === "percentage" && values.brokerBase === "net";
        if (rate) {
          brokerage = {
            broker_id: values.broker,
            rate,
            due_on: brokerDueOn === "" ? null : brokerDueOn,
            ...(onNet ? { on_net: true } : {}),
          };
        }
      }
      if (isTooLong(values.notes)) add("notes", TEXT_TOO_LONG);
      const sale = kind === "sale";
      if (sale) {
        for (const issue of qualityRowsIssues(values.qualityItems)) {
          failed = true;
          context.addIssue({
            code: "custom",
            message: issue.message,
            path: ["qualityItems", ...issue.path],
            input: values.qualityItems,
          });
        }
      }
      if (failed || kind === null || pricing === null || modality === null) return z.NEVER;
      const notes = values.notes.trim();
      const number = values.number.trim();
      return {
        kind,
        number: number === "" ? null : number,
        numberTouched: values.numberTouched,
        numberSuggestion: values.numberSuggestion,
        partner_id: values.partner ?? "",
        product_id: values.product ?? "",
        harvest_id: values.harvest ?? "",
        quantity: !byValue && typeof quantity === "number" ? quantity : null,
        agreed_value: byValue && typeof agreedValue === "number" ? agreedValue : null,
        pricing,
        price_per_sack: pricing === "fixed" && typeof values.price === "number" ? values.price : null,
        premium: needsPremium(kind, pricing) && typeof values.premium === "number" ? values.premium : null,
        payment_modality: modality,
        payment_term_days: needsDays(modality, term) && typeof days === "number" ? days : null,
        payment_due_on: byDate ? dueOn : null,
        delivery_from: from,
        delivery_until: until,
        notes: notes === "" ? null : notes,
        brokerage,
        quality_items: sale ? qualityItemsBody(values.qualityItems) : null,
        qualityTouched: values.qualityTouched,
        barter_ids: sale ? (byValue ? [] : values.barter) : null,
        additional_buyer_ids: sale ? values.buyers : null,
      };
    });
}
