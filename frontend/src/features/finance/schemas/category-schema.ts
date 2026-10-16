import { z } from "zod";

import { nameSchema } from "@/lib/form-schemas";

import { CATEGORY_KINDS, type CategoryKind } from "../lib/labels";

export const CATEGORY_MESSAGES = {
  name: "Informe o nome da categoria.",
  kind: "Escolha se é despesa ou receita.",
};

const categoryName = nameSchema({ requiredMessage: CATEGORY_MESSAGES.name });

export const categoryCreateSchema = z.object({
  name: categoryName,
  kind: z
    .enum(CATEGORY_KINDS, { error: CATEGORY_MESSAGES.kind })
    .nullable()
    .transform((kind, context): CategoryKind => {
      if (kind === null) {
        context.addIssue({ code: "custom", message: CATEGORY_MESSAGES.kind, input: kind });
        return z.NEVER;
      }
      return kind;
    }),
});

export const categoryRenameSchema = z.object({ name: categoryName });

export type CategoryCreateInput = z.input<typeof categoryCreateSchema>;
export type CategoryCreateValues = z.output<typeof categoryCreateSchema>;
export type CategoryRenameInput = z.input<typeof categoryRenameSchema>;
export type CategoryRenameValues = z.output<typeof categoryRenameSchema>;
