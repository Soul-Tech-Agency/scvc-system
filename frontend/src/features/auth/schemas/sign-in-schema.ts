import { z } from "zod";

import { contactSchema } from "@/lib/form-schemas";

export const signInSchema = z.object({
  contact: contactSchema(),
});

export type SignInInput = z.input<typeof signInSchema>;
export type SignInValues = z.output<typeof signInSchema>;
