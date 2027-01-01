import { z } from "zod";

import { DATE_MESSAGES, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

import { TEXT_TOO_LONG, isTooLong } from "../../lib/text-limits";
import type { BillingBasis, ServiceLineBody, ServicePaymentModality, ServicePricing, ServiceType } from "../api/types";

export const SERVICE_NUMBER_MAX_LENGTH = 30;
export const QUANTITY_UNITS = ["sc", "kg"] as const;
export const SERVICE_PRICE_CAP = 10_000_000_000_000;

export const SERVICE_FORM_MESSAGES = {
  numberBlank: "Não pode ficar em branco depois de definido.",
  numberTooLong: "Use no máximo 30 caracteres.",
  partner: "Escolha o cliente.",
  product: "Escolha o produto.",
  harvest: "Escolha a safra do contrato.",
  lines: "Escolha pelo menos um serviço.",
  pricing: { cleaning: "Escolha como cobrar a limpeza.", drying: "Escolha como cobrar a secagem." },
  priceRequired: "Informe o preço.",
  pricePositive: "Informe um valor maior que zero.",
  priceTooLarge: "Informe um valor de até R$ 100.000.000.000,00.",
  baseRequired: "Informe a umidade base, de 0 a 100.",
  baseRange: "Use de 0 a 100.",
  baseDecimals: "Use até 3 casas decimais.",
  basis: "Escolha o peso usado na cobrança.",
  from: "Informe o início do período.",
  until: "Informe o fim do período.",
  untilBefore: "A data final não pode ser antes da inicial.",
  modality: "Escolha como será o pagamento.",
  term: "Escolha o prazo: dias ou uma data.",
  days: "Informe os dias. Use 0 para o mesmo dia.",
  daysInvalid: "Use um número inteiro, de 0 em diante.",
  dueOn: "Informe a data de vencimento.",
  estimate: "A quantidade deve ser maior que zero.",
};

export type ServiceLineInput = {
  on: boolean;
  pricing: ServicePricing | null;
  price: NumberFieldValue;
  base: string;
};

export type ServiceContractFormInput = {
  number: string;
  numberTouched: boolean;
  numberSuggestion: string;
  partner: string | null;
  product: string | null;
  harvest: string | null;
  services: boolean;
  cleaning: ServiceLineInput;
  drying: ServiceLineInput;
  basis: BillingBasis | null;
  deliveryFrom: string;
  deliveryUntil: string;
  modality: ServicePaymentModality | null;
  term: "days" | "date";
  days: string;
  dueOn: string;
  estimate: NumberFieldValue;
  unit: (typeof QUANTITY_UNITS)[number];
  notes: string;
};

export type ServiceContractFormValues = {
  number: string | null;
  numberTouched: boolean;
  numberSuggestion: string;
  partner_id: string;
  product_id: string;
  harvest_id: string;
  lines: ServiceLineBody[];
  billing_basis: BillingBasis;
  delivery_from: string;
  delivery_until: string;
  payment_modality: ServicePaymentModality;
  payment_term_days: number | null;
  payment_due_on: string | null;
  estimated_quantity: number | null;
  notes: string | null;
};

export const EMPTY_LINE: ServiceLineInput = { on: false, pricing: null, price: null, base: "" };

export function parseBase(text: string): { value: string } | { error: string } {
  const trimmed = text.trim().replace(",", ".");
  if (trimmed === "") return { error: SERVICE_FORM_MESSAGES.baseRequired };
  const match = /^(\d+)(?:\.(\d+))?$/.exec(trimmed);
  if (!match) return { error: SERVICE_FORM_MESSAGES.baseRange };
  const whole = Number(match[1]);
  const fraction = match[2] ?? "";
  if (fraction.length > 3) return { error: SERVICE_FORM_MESSAGES.baseDecimals };
  if (whole > 100 || (whole === 100 && /[1-9]/.test(fraction))) return { error: SERVICE_FORM_MESSAGES.baseRange };
  return { value: fraction ? `${whole}.${fraction}` : String(whole) };
}

const lineSchema = z.object({
  on: z.boolean(),
  pricing: z.custom<ServicePricing | null>(),
  price: z.custom<NumberFieldValue>(),
  base: z.string(),
});

export function serviceContractSchema({ editing = false }: { editing?: boolean } = {}) {
  return z
    .object({
      number: z.string(),
      numberTouched: z.boolean(),
      numberSuggestion: z.string(),
      partner: z.string().nullable(),
      product: z.string().nullable(),
      harvest: z.string().nullable(),
      services: z.boolean(),
      cleaning: lineSchema,
      drying: lineSchema,
      basis: z.custom<BillingBasis | null>(),
      deliveryFrom: z.string(),
      deliveryUntil: z.string(),
      modality: z.custom<ServicePaymentModality | null>(),
      term: z.enum(["days", "date"]),
      days: z.string(),
      dueOn: z.string(),
      estimate: z.custom<NumberFieldValue>(),
      unit: z.enum(QUANTITY_UNITS),
      notes: z.string(),
    })
    .transform((values, context): ServiceContractFormValues => {
      let failed = false;
      const add = (path: (string | number)[], message: string) => {
        failed = true;
        context.addIssue({ code: "custom", message, path, input: undefined });
      };

      const number = values.number.trim();
      if (editing && number === "") add(["number"], SERVICE_FORM_MESSAGES.numberBlank);
      else if (number.length > SERVICE_NUMBER_MAX_LENGTH) add(["number"], SERVICE_FORM_MESSAGES.numberTooLong);
      if (values.partner === null) add(["partner"], SERVICE_FORM_MESSAGES.partner);
      if (values.product === null) add(["product"], SERVICE_FORM_MESSAGES.product);
      if (values.harvest === null) add(["harvest"], SERVICE_FORM_MESSAGES.harvest);

      const lines: ServiceLineBody[] = [];
      const types: ServiceType[] = ["cleaning", "drying"];
      for (const type of types) {
        const line = values[type];
        if (!line.on) continue;
        const pricing = line.pricing;
        if (pricing === null) add([type, "pricing"], SERVICE_FORM_MESSAGES.pricing[type]);
        const price = line.price;
        if (price === null) add([type, "price"], SERVICE_FORM_MESSAGES.priceRequired);
        else if (isInvalidNumber(price)) add([type, "price"], price.invalid);
        else if (price <= 0) add([type, "price"], SERVICE_FORM_MESSAGES.pricePositive);
        else if (price > SERVICE_PRICE_CAP) add([type, "price"], SERVICE_FORM_MESSAGES.priceTooLarge);
        let base: string | null = null;
        if (pricing === "per_sack_per_moisture_point") {
          const parsed = parseBase(line.base);
          if ("error" in parsed) add([type, "base"], parsed.error);
          else base = parsed.value;
        }
        if (pricing && typeof price === "number") {
          lines.push({
            service_type: type,
            pricing,
            price,
            ...(pricing === "per_sack_per_moisture_point" ? { base_moisture: base } : {}),
          });
        }
      }
      if (!values.cleaning.on && !values.drying.on) add(["services"], SERVICE_FORM_MESSAGES.lines);
      if (values.basis === null) add(["basis"], SERVICE_FORM_MESSAGES.basis);

      const from = values.deliveryFrom.trim();
      const until = values.deliveryUntil.trim();
      if (from === "") add(["deliveryFrom"], SERVICE_FORM_MESSAGES.from);
      else if (!isCalendarDate(from)) add(["deliveryFrom"], DATE_MESSAGES.invalid);
      if (until === "") add(["deliveryUntil"], SERVICE_FORM_MESSAGES.until);
      else if (!isCalendarDate(until)) add(["deliveryUntil"], DATE_MESSAGES.invalid);
      else if (isCalendarDate(from) && until < from) add(["deliveryUntil"], SERVICE_FORM_MESSAGES.untilBefore);

      let days: number | null = null;
      let dueOn: string | null = null;
      if (values.modality === null) add(["modality"], SERVICE_FORM_MESSAGES.modality);
      else if (values.modality === "term") {
        if (values.term === "days") {
          const text = values.days.trim();
          if (text === "") add(["days"], SERVICE_FORM_MESSAGES.days);
          else if (!/^\d+$/.test(text) || Number(text) > 2_147_483_647) add(["days"], SERVICE_FORM_MESSAGES.daysInvalid);
          else days = Number(text);
        } else {
          const text = values.dueOn.trim();
          if (text === "") add(["dueOn"], SERVICE_FORM_MESSAGES.dueOn);
          else if (!isCalendarDate(text)) add(["dueOn"], DATE_MESSAGES.invalid);
          else dueOn = text;
        }
      }

      const estimate = values.estimate;
      if (isInvalidNumber(estimate)) add(["estimate"], estimate.invalid);
      else if (typeof estimate === "number" && estimate <= 0) add(["estimate"], SERVICE_FORM_MESSAGES.estimate);
      if (isTooLong(values.notes)) add(["notes"], TEXT_TOO_LONG);

      if (
        failed ||
        values.partner === null ||
        values.product === null ||
        values.harvest === null ||
        values.basis === null ||
        values.modality === null
      ) {
        return z.NEVER;
      }
      const notes = values.notes.trim();
      return {
        number: number === "" ? null : number,
        numberTouched: values.numberTouched,
        numberSuggestion: values.numberSuggestion,
        partner_id: values.partner,
        product_id: values.product,
        harvest_id: values.harvest,
        lines,
        billing_basis: values.basis,
        delivery_from: from,
        delivery_until: until,
        payment_modality: values.modality,
        payment_term_days: days,
        payment_due_on: dueOn,
        estimated_quantity: typeof estimate === "number" ? estimate : null,
        notes: notes === "" ? null : notes,
      };
    });
}
