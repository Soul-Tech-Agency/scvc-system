import { z } from "zod";

import { documentSchema, emailSchema, nameSchema, phoneSchema } from "@/lib/form-schemas";

export const CHANNELS = ["whatsapp", "email"] as const;

export const signUpSchema = z.object({
  name: nameSchema({ requiredMessage: "Informe seu nome." }),
  document: documentSchema(),
  email: z.string().transform((raw, context) => {
    if (raw.trim() === "") return null;
    const result = emailSchema().safeParse(raw);
    if (result.success) return result.data;
    context.addIssue({ code: "custom", message: result.error.issues[0]?.message ?? "", input: raw });
    return z.NEVER;
  }),
  phone: phoneSchema({ requiredMessage: "Informe o celular com DDD." }),
  confirmation_channel: z.enum(CHANNELS),
});

export type SignUpInput = z.input<typeof signUpSchema>;
export type SignUpValues = z.output<typeof signUpSchema>;
