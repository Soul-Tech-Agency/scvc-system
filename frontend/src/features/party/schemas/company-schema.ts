import { z } from "zod";

import { documentSchema, nameSchema } from "@/lib/form-schemas";

export const COMPANY_KINDS = ["farm", "grain_merchant"] as const;

const KIND_REQUIRED = "Escolha o tipo de companhia.";

const companyName = nameSchema({ requiredMessage: "Informe o nome da companhia." });

export const companyCreateSchema = z.object({
  name: companyName,
  document: documentSchema(),
  kind: z
    .enum(COMPANY_KINDS, { error: KIND_REQUIRED })
    .nullable()
    .transform((kind, context) => {
      if (kind === null) {
        context.addIssue({ code: "custom", message: KIND_REQUIRED, input: kind });
        return z.NEVER;
      }
      return kind;
    }),
});

export type CompanyCreateInput = z.input<typeof companyCreateSchema>;
export type CompanyCreateValues = z.output<typeof companyCreateSchema>;

export const companyRenameSchema = z.object({ name: companyName });

export type CompanyRenameInput = z.input<typeof companyRenameSchema>;
export type CompanyRenameValues = z.output<typeof companyRenameSchema>;
