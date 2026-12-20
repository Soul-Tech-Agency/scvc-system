import { z } from "zod";

import { isInvalidNumber, type NumberFieldValue } from "@/lib/form-schemas";
import { GRAMS_PER_SACA, formatQuantity } from "@/lib/units";

export const COVER_REASON_MAX = 200;

export const COVER_ENTRY_MESSAGES = {
  quantityRequired: "Informe a quantidade.",
  quantityPositive: "Informe um valor maior que zero.",
  reasonRequired: "Informe o motivo.",
  reasonTooLong: "Use no máximo 200 caracteres.",
  quantityDecimals: "Use até 2 casas decimais.",
} as const;

const GRAMS_PER_HUNDREDTH_OF_A_KG = 10;

export function hasTwoKgDecimalsAtMost(grams: number): boolean {
  return grams % GRAMS_PER_HUNDREDTH_OF_A_KG === 0;
}

export function coverQuantityValue(value: NumberFieldValue): NumberFieldValue {
  return typeof value === "number" && !hasTwoKgDecimalsAtMost(value)
    ? { invalid: COVER_ENTRY_MESSAGES.quantityDecimals }
    : value;
}

const HUNDREDTH_OF_A_SACK = GRAMS_PER_SACA / 100;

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
  const entry = inKilos ? formatQuantity(quantity, "kg") : formatQuantity(quantity, "sc");
  const left = inKilos ? formatQuantity(remaining, "kg") : sacksDown(remaining);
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
      } else if (!hasTwoKgDecimalsAtMost(quantity)) {
        context.addIssue({ code: "custom", path: ["quantity"], message: COVER_ENTRY_MESSAGES.quantityDecimals });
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
