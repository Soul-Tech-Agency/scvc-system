import { z } from "zod";

import { DATE_MESSAGES, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

import type { BillingBasis, ServiceLineBody, ServicePaymentModality, ServicePricing, ServiceType } from "../api/types";
import { waiverLimit } from "../lib/names";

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
  waiverUntil: "Informe até quando a taxa é isenta.",
  waiverBefore: "A data não pode ser antes do início do período.",
  waiverLimit: "A isenção pode valer até 1 ano depois do fim do período.",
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
  waives: boolean;
  waivesUntil: string;
  waivesUntilTouched: boolean;
  notes: string;
};

export type ServiceContractFormValues = {
  number: string | null;
  numberTouched: boolean;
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
  waives_withdrawal_fee: boolean;
  waives_withdrawal_fee_until: string | null;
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
      waives: z.boolean(),
      waivesUntil: z.string(),
      waivesUntilTouched: z.boolean(),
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

      let waivesUntil: string | null = null;
      if (values.waives) {
        const text = values.waivesUntil.trim();
        if (text === "") add(["waivesUntil"], SERVICE_FORM_MESSAGES.waiverUntil);
        else if (!isCalendarDate(text)) add(["waivesUntil"], DATE_MESSAGES.invalid);
        else if (isCalendarDate(from) && text < from) add(["waivesUntil"], SERVICE_FORM_MESSAGES.waiverBefore);
        else if (isCalendarDate(until) && text > waiverLimit(until)) add(["waivesUntil"], SERVICE_FORM_MESSAGES.waiverLimit);
        else waivesUntil = text;
      }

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
        waives_withdrawal_fee: values.waives,
        waives_withdrawal_fee_until: waivesUntil,
        notes: notes === "" ? null : notes,
      };
    });
}
