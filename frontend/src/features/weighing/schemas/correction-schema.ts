import { TZDate } from "@date-fns/tz";
import { format } from "date-fns";
import { z } from "zod";

import { type DecimalFieldValue, isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { TIME_ZONE } from "@/lib/formatters";
import { formatQuantity, kgDecimalToGrams } from "@/lib/units";
import { isCalendarDate } from "@/lib/validators";

import type { Direction } from "../api/tickets";
import type { CodeChoice } from "../lib/code-choice";
import {
  MANUAL_DISCOUNTS,
  sumsAboveWhole,
  type ManualDiscountsBody,
  type ManualDiscountsInput,
} from "../lib/manual-discounts";
import {
  MANUAL_GROSS_MAX_KG,
  MANUAL_LIMIT_MESSAGES,
  MANUAL_MAX_TRAILER_PLATES,
  MANUAL_SOURCE_DOCUMENT_MAX,
} from "../lib/manual-limits";
import { reasonSchema } from "./reason-schema";

export const CORRECTION_MESSAGES = {
  scaleCode: "Informe o código do ticket.",
  direction: "Escolha o sentido.",
  gross: "Informe o peso bruto.",
  grossBelowTare: "O peso bruto não pode ser menor que a tara.",
  tare: "Informe a tara.",
  tarePositive: "A tara deve ser maior que zero.",
  firstRequired: "Informe a data e a hora da 1ª pesagem.",
  secondRequired: "Informe a data e a hora da 2ª pesagem.",
  date: "Data inválida. Use dd/mm/aaaa.",
  time: "Hora inválida. Use hh:mm.",
  secondBeforeFirst: "A 2ª pesagem não pode ser antes da 1ª.",
  discount: "Escolha o desconto.",
  measured: "Use um número maior ou igual a zero.",
  percentage: "Use um percentual de 0 a 100.",
  decimals: "Use até 3 casas decimais.",
  discountWeight: "Informe o peso descontado.",
  discountsAboveWhole: "Os descontos somam mais de 100% do peso líquido.",
  manualProduct: "Escolha o produto.",
  manualProducer: "Escolha o produtor ou o estoque da companhia.",
  ...MANUAL_LIMIT_MESSAGES,
};

export function discountsAboveNet(totalGrams: number, netGrams: number): string {
  return `Os descontos somam ${formatQuantity(totalGrams, "kg")} e passam do peso líquido (${formatQuantity(netGrams, "kg")}). Confira os pesos.`;
}

const TIME = /^([01]\d|2[0-3]):([0-5]\d)$/;
const INSTANT_FORMAT = "yyyy-MM-dd'T'HH:mm:ssxxx";
const DECIMAL = /^\d+(,\d+)?$/;
const MAX_DECIMALS = 3;

export function isTime(value: string): boolean {
  return TIME.test(value);
}

export function normalizePlate(text: string): string {
  return text.replace(/[^\p{L}\p{N}]/gu, "").toLocaleUpperCase("pt-BR");
}

export function brasiliaParts(iso: string): { date: string; time: string } {
  const instant = new TZDate(new Date(iso).getTime(), TIME_ZONE);
  return { date: format(instant, "yyyy-MM-dd"), time: format(instant, "HH:mm") };
}

export function brasiliaInstant(date: string, time: string): string {
  const [year, month, day] = date.split("-").map(Number);
  const [hours, minutes] = time.split(":").map(Number);
  return format(new TZDate(year, month - 1, day, hours, minutes, 0, 0, TIME_ZONE), INSTANT_FORMAT);
}

export type DecimalResult = { ok: true; value: string | null } | { ok: false; message: string };

export function canonicalDecimal(text: string, { percentage = false } = {}): DecimalResult {
  const trimmed = text.trim();
  if (trimmed === "") return { ok: true, value: null };
  const comma = trimmed.includes(",") ? trimmed : trimmed.replace(".", ",");
  const invalid = percentage ? CORRECTION_MESSAGES.percentage : CORRECTION_MESSAGES.measured;
  if (!DECIMAL.test(comma)) return { ok: false, message: invalid };
  const [rawWhole, rawFraction = ""] = comma.split(",");
  if (rawFraction.length > MAX_DECIMALS) return { ok: false, message: CORRECTION_MESSAGES.decimals };
  const whole = rawWhole.replace(/^0+(?=\d)/, "");
  const fraction = rawFraction.replace(/0+$/, "");
  if (percentage && (Number(whole) > 100 || (Number(whole) === 100 && fraction !== ""))) {
    return { ok: false, message: CORRECTION_MESSAGES.percentage };
  }
  return { ok: true, value: fraction ? `${whole}.${fraction}` : whole };
}

export function manualDiscountPercentages(typed: ManualDiscountsInput): ManualDiscountsBody | null {
  const percentages: ManualDiscountsBody = {};
  for (const { kind } of MANUAL_DISCOUNTS) {
    const result = canonicalDecimal(typed[kind], { percentage: true });
    if (!result.ok) return null;
    if (result.value !== null && Number(result.value) > 0) percentages[kind] = result.value;
  }
  return percentages;
}

export function manualDiscountIssues(typed: ManualDiscountsInput): { path: string[]; message: string }[] {
  const percentages = manualDiscountPercentages(typed);
  if (percentages) {
    return sumsAboveWhole(percentages)
      ? [{ path: ["manual_discounts"], message: CORRECTION_MESSAGES.discountsAboveWhole }]
      : [];
  }
  return MANUAL_DISCOUNTS.flatMap(({ kind }) => {
    const result = canonicalDecimal(typed[kind], { percentage: true });
    return result.ok ? [] : [{ path: ["manual_discounts", kind], message: result.message }];
  });
}

export type DiscountRowInput = {
  alias: CodeChoice | null;
  measured_value: string;
  discount_percentage: string;
  weight_kg: DecimalFieldValue;
};

export type CorrectionInput = {
  scale_code: string;
  direction: string;
  gross_weight_kg: NumberFieldValue;
  tare_weight_kg: NumberFieldValue;
  first_date: string;
  first_time: string;
  second_date: string;
  second_time: string;
  tractor_plate: string;
  trailer_plates: { value: string }[];
  product: CodeChoice | null;
  producer: CodeChoice | null;
  customer: CodeChoice | null;
  carrier: CodeChoice | null;
  driver: CodeChoice | null;
  grain_merchant: CodeChoice | null;
  discounts: DiscountRowInput[];
  manual_discounts: ManualDiscountsInput;
  third_party: boolean;
  reason: string;
  manual: boolean;
  source_document: string;
};

function wholeNumber(value: NumberFieldValue): number | null {
  return typeof value === "number" ? value : null;
}

export function validInstant(date: string, time: string): string | null {
  return isCalendarDate(date) && isTime(time) ? brasiliaInstant(date, time) : null;
}

type Issue = { path: (string | number)[]; message: string };

function weighingIssues(prefix: "first" | "second", date: string, time: string, required: string): Issue[] {
  const issues: Issue[] = [];
  if (date.trim() === "") issues.push({ path: [`${prefix}_date`], message: required });
  else if (!isCalendarDate(date)) issues.push({ path: [`${prefix}_date`], message: CORRECTION_MESSAGES.date });
  if (time.trim() === "") issues.push({ path: [`${prefix}_time`], message: required });
  else if (!isTime(time)) issues.push({ path: [`${prefix}_time`], message: CORRECTION_MESSAGES.time });
  return issues;
}

function numberIssue(value: NumberFieldValue, path: string, required: string): Issue | null {
  if (value === null) return { path: [path], message: required };
  if (isInvalidNumber(value)) return { path: [path], message: value.invalid };
  return null;
}

function decimalIssue(value: DecimalFieldValue, required: string): string | null {
  if (value === null) return required;
  return isInvalidNumber(value) ? value.invalid : null;
}

function manualIssues(values: CorrectionInput): Issue[] {
  const issues: Issue[] = [];
  if (!values.product) issues.push({ path: ["product"], message: CORRECTION_MESSAGES.manualProduct });
  if (!values.producer) issues.push({ path: ["producer"], message: CORRECTION_MESSAGES.manualProducer });
  const gross = wholeNumber(values.gross_weight_kg);
  if (gross !== null && gross > MANUAL_GROSS_MAX_KG) {
    issues.push({ path: ["gross_weight_kg"], message: CORRECTION_MESSAGES.grossAboveMax });
  }
  const plates = values.trailer_plates.filter((each) => normalizePlate(each.value) !== "").length;
  if (plates > MANUAL_MAX_TRAILER_PLATES) {
    issues.push({ path: ["trailer_plates"], message: CORRECTION_MESSAGES.trailerPlatesMax });
  }
  if ([...values.source_document.trim()].length > MANUAL_SOURCE_DOCUMENT_MAX) {
    issues.push({ path: ["source_document"], message: MANUAL_LIMIT_MESSAGES.sourceDocumentLong });
  }
  if (values.direction !== "outbound") issues.push(...manualDiscountIssues(values.manual_discounts));
  return issues;
}

export function correctionIssues(values: CorrectionInput): Issue[] {
  const issues: Issue[] = values.manual ? manualIssues(values) : [];
  if (!values.manual && values.scale_code.trim() === "") issues.push({ path: ["scale_code"], message: CORRECTION_MESSAGES.scaleCode });
  if (values.direction !== "inbound" && values.direction !== "outbound") {
    issues.push({ path: ["direction"], message: CORRECTION_MESSAGES.direction });
  }
  const gross = numberIssue(values.gross_weight_kg, "gross_weight_kg", CORRECTION_MESSAGES.gross);
  const tare = numberIssue(values.tare_weight_kg, "tare_weight_kg", CORRECTION_MESSAGES.tare);
  if (gross) issues.push(gross);
  if (tare) issues.push(tare);
  const grossKg = wholeNumber(values.gross_weight_kg);
  const tareKg = wholeNumber(values.tare_weight_kg);
  if (!tare && tareKg !== null && tareKg <= 0) {
    issues.push({ path: ["tare_weight_kg"], message: CORRECTION_MESSAGES.tarePositive });
  }
  if (!gross && grossKg !== null && tareKg !== null && grossKg < tareKg) {
    issues.push({ path: ["gross_weight_kg"], message: CORRECTION_MESSAGES.grossBelowTare });
  }
  const first = weighingIssues("first", values.first_date, values.first_time, CORRECTION_MESSAGES.firstRequired);
  const second = weighingIssues("second", values.second_date, values.second_time, CORRECTION_MESSAGES.secondRequired);
  issues.push(...first, ...second);
  if (first.length === 0 && second.length === 0) {
    const firstAt = brasiliaInstant(values.first_date, values.first_time);
    const secondAt = brasiliaInstant(values.second_date, values.second_time);
    if (new Date(secondAt).getTime() < new Date(firstAt).getTime()) {
      issues.push({ path: ["second_date"], message: CORRECTION_MESSAGES.secondBeforeFirst });
    }
  }
  let total = 0;
  values.discounts.forEach((row, index) => {
    if (row.alias === null) issues.push({ path: ["discounts", index, "alias"], message: CORRECTION_MESSAGES.discount });
    const measured = canonicalDecimal(row.measured_value);
    if (!measured.ok) issues.push({ path: ["discounts", index, "measured_value"], message: measured.message });
    const percentage = canonicalDecimal(row.discount_percentage, { percentage: true });
    if (!percentage.ok) {
      issues.push({ path: ["discounts", index, "discount_percentage"], message: percentage.message });
    }
    const weight = decimalIssue(row.weight_kg, CORRECTION_MESSAGES.discountWeight);
    if (weight) issues.push({ path: ["discounts", index, "weight_kg"], message: weight });
    total += (typeof row.weight_kg === "string" ? kgDecimalToGrams(row.weight_kg) : null) ?? 0;
  });
  if (grossKg !== null && tareKg !== null && total > (grossKg - tareKg) * 1000) {
    issues.push({ path: ["discounts"], message: discountsAboveNet(total, (grossKg - tareKg) * 1000) });
  }
  return issues;
}

const choice = z.custom<CodeChoice | null>();

export const correctionSchema = z
  .object({
    scale_code: z.string(),
    direction: z.string(),
    gross_weight_kg: z.custom<NumberFieldValue>(),
    tare_weight_kg: z.custom<NumberFieldValue>(),
    first_date: z.string(),
    first_time: z.string(),
    second_date: z.string(),
    second_time: z.string(),
    tractor_plate: z.string(),
    trailer_plates: z.array(z.object({ value: z.string() })),
    product: choice,
    producer: choice,
    customer: choice,
    carrier: choice,
    driver: choice,
    grain_merchant: choice,
    discounts: z.array(
      z.object({
        alias: choice,
        measured_value: z.string(),
        discount_percentage: z.string(),
        weight_kg: z.custom<DecimalFieldValue>(),
      }),
    ),
    manual_discounts: z.custom<ManualDiscountsInput>(),
    third_party: z.boolean(),
    reason: z.string(),
    manual: z.boolean(),
    source_document: z.string(),
  })
  .superRefine((values, context) => {
    const issues = correctionIssues(values);
    const reason = reasonSchema.safeParse(values.reason);
    if (!reason.success) {
      issues.push({ path: ["reason"], message: reason.error.issues[0]?.message ?? "" });
    }
    for (const issue of issues) {
      context.addIssue({ code: "custom", path: issue.path, message: issue.message, input: values });
    }
  });

export type CorrectionValues = z.output<typeof correctionSchema>;

export function isDirection(value: string): value is Direction {
  return value === "inbound" || value === "outbound";
}
