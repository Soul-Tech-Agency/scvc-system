import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { GRAMS_PER_KG, GRAMS_PER_SACA, formatQuantity } from "@/lib/units";

export const COVER_REASON_MAX = 200;

export const COVER_ENTRY_MESSAGES = {
  quantityRequired: "Informe a quantidade.",
  quantityPositive: "Informe um valor maior que zero.",
  reasonRequired: "Informe o motivo.",
  reasonTooLong: "Use no máximo 200 caracteres.",
} as const;

const HUNDREDTH_OF_A_SACK = GRAMS_PER_SACA / 100;
const NO_BREAK_SPACE = "\u00a0";
const wholeKilos = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 0 });

export function kilosWithThreeDecimals(grams: number): string {
  const sign = grams < 0 ? "\u2212" : "";
  const absolute = Math.abs(grams);
  const kilos = Math.floor(absolute / GRAMS_PER_KG);
  const rest = String(absolute % GRAMS_PER_KG).padStart(3, "0");
  return `${sign}${wholeKilos.format(kilos)},${rest}${NO_BREAK_SPACE}kg`;
}

export function coverReason(text: string): string {
  return text.replace(/[\u0000-\u001f\u007f]+/g, " ").replace(/ {2,}/g, " ").trim();
}

export function coverReasonLength(text: string): number {
  return Array.from(coverReason(text)).length;
}

function sacksDown(grams: number): string {
  return formatQuantity(Math.floor(grams / HUNDREDTH_OF_A_SACK) * HUNDREDTH_OF_A_SACK, "sc");
}

export function coverExceedsMessage(
  quantity: number,
  remaining: number,
  productName: string,
  harvestName: string,
): string {
  const inKilos = quantity - remaining < HUNDREDTH_OF_A_SACK;
  const entry = inKilos ? kilosWithThreeDecimals(quantity) : formatQuantity(quantity, "sc");
  const left = inKilos ? kilosWithThreeDecimals(remaining) : sacksDown(remaining);
  return `A entrada de ${entry} passa do que falta cobrir do saldo negativo de ${productName} na safra ${harvestName}: ${left}. Lance no máximo ${left}.`;
}

export type CoverEntryLimits = { remaining: number; productName: string; harvestName: string };

export function coverEntrySchema({ remaining, productName, harvestName }: CoverEntryLimits) {
  return z
    .object({
      quantity: z.custom<NumberFieldValue>(() => true),
      reason: z.string(),
    })
    .superRefine(({ quantity, reason }, context) => {
      if (quantity === null) {
        context.addIssue({ code: "custom", path: ["quantity"], message: COVER_ENTRY_MESSAGES.quantityRequired });
      } else if (isInvalidNumber(quantity)) {
        context.addIssue({ code: "custom", path: ["quantity"], message: quantity.invalid });
      } else if (quantity <= 0) {
        context.addIssue({ code: "custom", path: ["quantity"], message: COVER_ENTRY_MESSAGES.quantityPositive });
      } else if (quantity > remaining) {
        context.addIssue({
          code: "custom",
          path: ["quantity"],
          message: coverExceedsMessage(quantity, remaining, productName, harvestName),
        });
      }
      const length = coverReasonLength(reason);
      if (length === 0) {
        context.addIssue({ code: "custom", path: ["reason"], message: COVER_ENTRY_MESSAGES.reasonRequired });
      } else if (length > COVER_REASON_MAX) {
        context.addIssue({ code: "custom", path: ["reason"], message: COVER_ENTRY_MESSAGES.reasonTooLong });
      }
    })
    .transform(({ quantity, reason }) => ({
      quantity: typeof quantity === "number" ? quantity : 0,
      reason: coverReason(reason),
    }));
}

export type CoverEntryInput = z.input<ReturnType<typeof coverEntrySchema>>;
export type CoverEntryValues = z.output<ReturnType<typeof coverEntrySchema>>;
