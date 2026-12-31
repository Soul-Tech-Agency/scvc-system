import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { isCalendarDate } from "@/lib/validators";

import {
  MANUAL_REASONS,
  type DuplicateCheckBody,
  type ManualPartners,
  type ManualReason,
  type ManualTicketBody,
} from "../lib/manual-ticket";
import { NO_MANUAL_DISCOUNTS, manualDiscountsTotal, type ManualDiscountsInput } from "../lib/manual-discounts";
import type { Direction } from "../api/tickets";
import {
  brasiliaInstant,
  isTime,
  manualDiscountIssues,
  manualDiscountPercentages,
  normalizePlate,
} from "./correction-schema";

import {
  MANUAL_GROSS_CONFIRM_FROM_KG,
  MANUAL_GROSS_MAX_KG,
  MANUAL_LIMIT_MESSAGES,
  MANUAL_MAX_TRAILER_PLATES,
  MANUAL_OWN_STOCK,
  MANUAL_REASON_OTHER_MIN,
  MANUAL_SOURCE_DOCUMENT_COUNTER_FROM,
  MANUAL_SOURCE_DOCUMENT_MAX,
} from "../lib/manual-limits";
import { TEXT_MAX_LENGTH, TEXT_TOO_LONG } from "../lib/text-limits";

export const MAX_TRAILER_PLATES = MANUAL_MAX_TRAILER_PLATES;
export const OWN_STOCK = MANUAL_OWN_STOCK;
export {
  MANUAL_GROSS_CONFIRM_FROM_KG,
  MANUAL_GROSS_MAX_KG,
  MANUAL_REASON_OTHER_MIN,
  MANUAL_SOURCE_DOCUMENT_COUNTER_FROM,
  MANUAL_SOURCE_DOCUMENT_MAX,
};
export const LET_STOCK_CHOOSE = "estoque-escolhe";

export const MANUAL_MESSAGES = {
  direction: "Escolha o sentido.",
  product: "Escolha o produto.",
  producer: "Escolha o produtor ou o estoque da companhia.",
  plate: "Informe a placa do cavalo.",
  gross: "Informe o peso bruto.",
  grossBelowTare: "O peso bruto não pode ser menor que a tara.",
  grossAboveMax: MANUAL_LIMIT_MESSAGES.grossAboveMax,
  trailerPlatesMax: MANUAL_LIMIT_MESSAGES.trailerPlatesMax,
  tare: "Informe a tara.",
  tarePositive: "A tara deve ser maior que zero.",
  secondRequired: "Informe a data e a hora da 2ª pesagem.",
  bothTogether: "Informe a data e a hora juntas.",
  date: "Data inválida. Use dd/mm/aaaa.",
  time: "Hora inválida. Use hh:mm.",
  future: "A data da pesagem não pode ser depois de agora.",
  secondBeforeFirst: "A 2ª pesagem não pode ser antes da 1ª.",
  reasonText: "Explique o motivo.",
  reasonTextShort: "Use pelo menos 10 caracteres.",
  reasonTextLong: TEXT_TOO_LONG,
  reasonTextControl: "O motivo não pode ter quebra de linha nem caracteres de controle.",
  sourceDocumentLong: MANUAL_LIMIT_MESSAGES.sourceDocumentLong,
  missingRecord: "Algum cadastro deixou de existir: o produto, um parceiro ou a safra. Escolha de novo.",
};

export type ManualTicketInput = {
  direction: string;
  product_id: string | null;
  producer: string | null;
  customer: string | null;
  harvest_id: string;
  records: string;
  gross_weight_kg: NumberFieldValue;
  tare_weight_kg: NumberFieldValue;
  manual_discounts: ManualDiscountsInput;
  second_date: string;
  second_time: string;
  first_date: string;
  first_time: string;
  reason: string;
  reason_text: string;
  source_document: string;
  tractor_plate: string;
  trailer_plates: { value: string }[];
  carrier: string | null;
  driver: string | null;
  grain_merchant: string | null;
};

export function manualTicketDefaults(today: string): ManualTicketInput {
  return {
    direction: "",
    product_id: null,
    producer: null,
    customer: null,
    harvest_id: LET_STOCK_CHOOSE,
    records: "",
    gross_weight_kg: null,
    tare_weight_kg: null,
    manual_discounts: { ...NO_MANUAL_DISCOUNTS },
    second_date: today,
    second_time: "",
    first_date: "",
    first_time: "",
    reason: "",
    reason_text: "",
    source_document: "",
    tractor_plate: "",
    trailer_plates: [],
    carrier: null,
    driver: null,
    grain_merchant: null,
  };
}

export function keptForAnother(values: ManualTicketInput, today: string): ManualTicketInput {
  return {
    ...manualTicketDefaults(today),
    direction: values.direction,
    product_id: values.product_id,
    reason: values.reason,
    second_date: values.second_date,
  };
}

export function hasTypedAny(values: ManualTicketInput, names: readonly (keyof ManualTicketInput)[]): boolean {
  const empty = manualTicketDefaults("");
  return names.some((name) => JSON.stringify(values[name]) !== JSON.stringify(empty[name]));
}

const LINE_BREAKS = /\r\n|\r|\n/g;
const CONTROL = /\p{Cc}/u;

export function singleLine(text: string): string {
  return text.replace(LINE_BREAKS, " ");
}

export function textLength(text: string): number {
  return [...text.trim()].length;
}

export function isDirection(value: string): value is Direction {
  return value === "inbound" || value === "outbound";
}

export function isManualReason(value: string): value is ManualReason {
  return MANUAL_REASONS.some((reason) => reason === value);
}

export function wholeKilos(value: NumberFieldValue): number | null {
  return typeof value === "number" ? value : null;
}

export function netKilos(values: Pick<ManualTicketInput, "gross_weight_kg" | "tare_weight_kg">): number | null {
  const gross = wholeKilos(values.gross_weight_kg);
  const tare = wholeKilos(values.tare_weight_kg);
  if (gross === null || tare === null || gross < tare) return null;
  return gross - tare;
}

export function finalGrams(
  values: Pick<ManualTicketInput, "direction" | "gross_weight_kg" | "tare_weight_kg" | "manual_discounts">,
): number | null {
  const net = netKilos(values);
  if (net === null) return null;
  const percentages = values.direction === "inbound" ? manualDiscountPercentages(values.manual_discounts) : {};
  return net * 1000 - manualDiscountsTotal(net * 1000, percentages ?? {});
}

export function needsWeightConfirmation(gross: number | null): boolean {
  return gross !== null && gross >= MANUAL_GROSS_CONFIRM_FROM_KG && gross <= MANUAL_GROSS_MAX_KG;
}

export function weighingInstant(date: string, time: string): string | null {
  return isCalendarDate(date) && isTime(time) ? brasiliaInstant(date, time) : null;
}

type Issue = { path: string; message: string };

function weighingIssues(
  prefix: "first" | "second",
  date: string,
  time: string,
  now: number,
): Issue[] {
  const issues: Issue[] = [];
  const hasDate = date.trim() !== "";
  const hasTime = time.trim() !== "";
  if (prefix === "first" && !hasDate && !hasTime) return issues;
  const missing = prefix === "second" ? MANUAL_MESSAGES.secondRequired : MANUAL_MESSAGES.bothTogether;
  if (!hasDate) issues.push({ path: `${prefix}_date`, message: missing });
  else if (!isCalendarDate(date)) issues.push({ path: `${prefix}_date`, message: MANUAL_MESSAGES.date });
  if (!hasTime) issues.push({ path: `${prefix}_time`, message: missing });
  else if (!isTime(time)) issues.push({ path: `${prefix}_time`, message: MANUAL_MESSAGES.time });
  if (issues.length === 0) {
    const instant = brasiliaInstant(date, time);
    if (new Date(instant).getTime() > now) issues.push({ path: `${prefix}_date`, message: MANUAL_MESSAGES.future });
  }
  return issues;
}

function numberIssue(value: NumberFieldValue, path: string, required: string): Issue | null {
  if (value === null) return { path, message: required };
  if (isInvalidNumber(value)) return { path, message: value.invalid };
  return null;
}

export function reasonTextIssue(text: string): string | null {
  const trimmed = text.trim();
  if (trimmed === "") return MANUAL_MESSAGES.reasonText;
  if (CONTROL.test(trimmed)) return MANUAL_MESSAGES.reasonTextControl;
  const length = textLength(trimmed);
  if (length < MANUAL_REASON_OTHER_MIN) return MANUAL_MESSAGES.reasonTextShort;
  if (length > TEXT_MAX_LENGTH) return MANUAL_MESSAGES.reasonTextLong;
  return null;
}

export function manualTicketIssues(values: ManualTicketInput, now: number = Date.now()): Issue[] {
  const issues: Issue[] = [];
  if (!isDirection(values.direction)) issues.push({ path: "direction", message: MANUAL_MESSAGES.direction });
  if (!values.product_id) issues.push({ path: "product_id", message: MANUAL_MESSAGES.product });
  if (!values.producer) issues.push({ path: "producer", message: MANUAL_MESSAGES.producer });
  if (!normalizePlate(values.tractor_plate)) issues.push({ path: "tractor_plate", message: MANUAL_MESSAGES.plate });
  const gross = numberIssue(values.gross_weight_kg, "gross_weight_kg", MANUAL_MESSAGES.gross);
  const tare = numberIssue(values.tare_weight_kg, "tare_weight_kg", MANUAL_MESSAGES.tare);
  if (gross) issues.push(gross);
  if (tare) issues.push(tare);
  const grossKg = wholeKilos(values.gross_weight_kg);
  const tareKg = wholeKilos(values.tare_weight_kg);
  if (!tare && tareKg !== null && tareKg <= 0) {
    issues.push({ path: "tare_weight_kg", message: MANUAL_MESSAGES.tarePositive });
  }
  if (!gross && grossKg !== null && grossKg > MANUAL_GROSS_MAX_KG) {
    issues.push({ path: "gross_weight_kg", message: MANUAL_MESSAGES.grossAboveMax });
  } else if (!gross && grossKg !== null && tareKg !== null && grossKg < tareKg) {
    issues.push({ path: "gross_weight_kg", message: MANUAL_MESSAGES.grossBelowTare });
  }
  if (values.direction !== "outbound") {
    for (const { path, message } of manualDiscountIssues(values.manual_discounts)) {
      issues.push({ path: path.join("."), message });
    }
  }
  const second = weighingIssues("second", values.second_date, values.second_time, now);
  const first = weighingIssues("first", values.first_date, values.first_time, now);
  issues.push(...second, ...first);
  const firstAt = weighingInstant(values.first_date, values.first_time);
  const secondAt = weighingInstant(values.second_date, values.second_time);
  if (second.length === 0 && first.length === 0 && firstAt && secondAt) {
    if (new Date(secondAt).getTime() < new Date(firstAt).getTime()) {
      issues.push({ path: "second_date", message: MANUAL_MESSAGES.secondBeforeFirst });
    }
  }
  if (values.reason === "other") {
    const message = reasonTextIssue(values.reason_text);
    if (message) issues.push({ path: "reason_text", message });
  }
  if (trailerPlates(values).length > MAX_TRAILER_PLATES) {
    issues.push({ path: "trailer_plates", message: MANUAL_MESSAGES.trailerPlatesMax });
  }
  if (textLength(values.source_document) > MANUAL_SOURCE_DOCUMENT_MAX) {
    issues.push({ path: "source_document", message: MANUAL_MESSAGES.sourceDocumentLong });
  }
  return issues;
}

const id = z.string().nullable();

export const manualTicketSchema = z
  .object({
    direction: z.string(),
    product_id: id,
    producer: id,
    customer: id,
    harvest_id: z.string(),
    records: z.string(),
    gross_weight_kg: z.custom<NumberFieldValue>(),
    tare_weight_kg: z.custom<NumberFieldValue>(),
    manual_discounts: z.custom<ManualDiscountsInput>(),
    second_date: z.string(),
    second_time: z.string(),
    first_date: z.string(),
    first_time: z.string(),
    reason: z.string(),
    reason_text: z.string(),
    source_document: z.string(),
    tractor_plate: z.string(),
    trailer_plates: z.array(z.object({ value: z.string() })),
    carrier: id,
    driver: id,
    grain_merchant: id,
  })
  .superRefine((values, context) => {
    for (const issue of manualTicketIssues(values)) {
      context.addIssue({ code: "custom", path: issue.path.split("."), message: issue.message, input: values });
    }
  });

export type ManualTicketValues = z.output<typeof manualTicketSchema>;

export function trailerPlates(values: Pick<ManualTicketInput, "trailer_plates">): string[] {
  return values.trailer_plates.map((each) => normalizePlate(each.value)).filter((value) => value !== "");
}

export function manualTicketBody(
  values: ManualTicketInput,
  { weightConfirmed, withHarvest }: { weightConfirmed: boolean; withHarvest: boolean },
): ManualTicketBody | null {
  const gross = wholeKilos(values.gross_weight_kg);
  const tare = wholeKilos(values.tare_weight_kg);
  const second = weighingInstant(values.second_date, values.second_time);
  const plate = normalizePlate(values.tractor_plate);
  if (!isDirection(values.direction) || !plate) return null;
  if (!values.product_id || !values.producer || gross === null || tare === null || !second) return null;
  const ownStock = values.producer === OWN_STOCK;
  const partners: ManualPartners = {};
  if (!ownStock) partners.producer = values.producer;
  if (values.customer) partners.customer = values.customer;
  if (values.carrier) partners.carrier = values.carrier;
  if (values.driver) partners.driver = values.driver;
  if (values.grain_merchant) partners.grain_merchant = values.grain_merchant;
  const first = weighingInstant(values.first_date, values.first_time);
  const trailers = trailerPlates(values);
  const document = singleLine(values.source_document).trim();
  const discounts = values.direction === "inbound" ? manualDiscountPercentages(values.manual_discounts) : null;
  const harvest = withHarvest && values.harvest_id !== LET_STOCK_CHOOSE ? values.harvest_id : null;
  return {
    direction: values.direction,
    product_id: values.product_id,
    partners,
    own_stock: ownStock,
    harvest_id: harvest,
    gross_weight_kg: gross,
    tare_weight_kg: tare,
    ...(discounts && Object.keys(discounts).length > 0 ? { manual_discounts: discounts } : {}),
    ...(first ? { first_weighing_at: first } : {}),
    second_weighing_at: second,
    tractor_plate: plate,
    ...(trailers.length > 0 ? { trailer_plates: trailers } : {}),
    ...(isManualReason(values.reason) ? { reason: values.reason } : {}),
    ...(values.reason === "other" ? { reason_text: singleLine(values.reason_text).trim() } : {}),
    ...(document ? { source_document: document } : {}),
    weight_confirmed: weightConfirmed,
  };
}

export function duplicateCheckBody(values: ManualTicketInput): DuplicateCheckBody | null {
  const plate = normalizePlate(values.tractor_plate);
  const second = weighingInstant(values.second_date, values.second_time);
  if (!plate || !second || !isDirection(values.direction)) return null;
  return { tractor_plate: plate, direction: values.direction, second_weighing_at: second };
}
