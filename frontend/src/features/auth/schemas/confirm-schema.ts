import { z } from "zod";

import { CODE_LENGTH } from "@/components/shared/code-input";
import { CODE_MESSAGES } from "@/components/shared/code-confirmation";
import { contactSchema } from "@/lib/form-schemas";

const code = z.string().regex(new RegExp(`^\\d{${CODE_LENGTH}}$`), { error: CODE_MESSAGES.incomplete });

export const confirmSchema = z.object({ code });

export const confirmWithContactSchema = z.object({
  contact: contactSchema(),
  code,
});

export type ConfirmInput = z.input<typeof confirmWithContactSchema>;
export type ConfirmValues = z.output<typeof confirmWithContactSchema>;
