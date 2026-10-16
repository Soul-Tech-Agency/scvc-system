import { z } from "zod";

import { nameSchema } from "@/lib/form-schemas";

export const TAX_PROFILE_MESSAGES = {
  name: "Informe o nome do perfil.",
} as const;

export const taxProfileSchema = z.object({
  name: nameSchema({ requiredMessage: TAX_PROFILE_MESSAGES.name }),
});

export type TaxProfileInput = z.input<typeof taxProfileSchema>;
export type TaxProfileValues = z.output<typeof taxProfileSchema>;
