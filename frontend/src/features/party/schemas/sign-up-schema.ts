import { z } from "zod";

import { documentSchema, emailSchema, nameSchema, phoneSchema } from "@/lib/form-schemas";

export const CHANNELS = ["whatsapp", "email"] as const;

export const signUpSchema = z.object({
  name: nameSchema({ requiredMessage: "Informe seu nome." }),
  document: documentSchema(),
  email: emailSchema(),
  phone: phoneSchema({ requiredMessage: "Informe o celular com DDD." }),
  confirmation_channel: z.enum(CHANNELS),
});

export type SignUpInput = z.input<typeof signUpSchema>;
export type SignUpValues = z.output<typeof signUpSchema>;
