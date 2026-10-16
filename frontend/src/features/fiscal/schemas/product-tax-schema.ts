import { z } from "zod";

import { ncmSchema } from "@/lib/form-schemas";

export const UNIT_MAX_LENGTH = 6;
export const DEFAULT_UNIT = "KG";

export const PRODUCT_TAX_MESSAGES = {
  unit: "Informe a unidade da nota.",
  unitLength: "A unidade na nota deve ter de 1 a 6 caracteres.",
} as const;

export const productTaxSchema = z.object({
  ncm: ncmSchema(),
  unit: z.string().transform((raw, context) => {
    const unit = raw.trim().toUpperCase();
    if (unit === "") {
      context.addIssue({ code: "custom", message: PRODUCT_TAX_MESSAGES.unit, input: raw });
      return z.NEVER;
    }
    if ([...unit].length > UNIT_MAX_LENGTH) {
      context.addIssue({ code: "custom", message: PRODUCT_TAX_MESSAGES.unitLength, input: raw });
      return z.NEVER;
    }
    return unit;
  }),
});

export type ProductTaxInput = z.input<typeof productTaxSchema>;
export type ProductTaxValues = z.output<typeof productTaxSchema>;
