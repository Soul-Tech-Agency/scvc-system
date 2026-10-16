import { z } from "zod";

import { contactSchema } from "@/lib/form-schemas";

export const MEMBER_ROLES = ["owner", "restricted"] as const;

export const MEMBER_CONTACT_REQUIRED = "Informe o e-mail ou celular da pessoa.";

export const personContactSchema = contactSchema({ requiredMessage: MEMBER_CONTACT_REQUIRED });

const role = z.enum(MEMBER_ROLES);
const permissions = z.array(z.string());

export const memberAddSchema = z.object({
  contact: personContactSchema,
  role,
  permissions,
});

export const memberEditSchema = z.object({ contact: z.string(), role, permissions });

export type MemberFormInput = z.input<typeof memberAddSchema>;
export type MemberFormValues = z.output<typeof memberAddSchema>;
