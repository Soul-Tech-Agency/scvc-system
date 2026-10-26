import { z } from "zod";

import { CODE_MESSAGES } from "@/components/shared/code-confirmation";
import { CODE_LENGTH } from "@/components/shared/code-input";
import { emailSchema, phoneSchema } from "@/lib/form-schemas";

import type { ContactChannel } from "../api/contact-changes";

export const SAME_CONTACT_MESSAGE = "Este já é o seu contato atual.";

export const NEW_CONTACT_REQUIRED: Readonly<Record<ContactChannel, string>> = {
  email: "Informe o novo e-mail.",
  phone: "Informe o celular com DDD.",
};

export function newContactSchema(channel: ContactChannel, current: string | null) {
  const base =
    channel === "email"
      ? emailSchema({ requiredMessage: NEW_CONTACT_REQUIRED.email })
      : phoneSchema({ requiredMessage: NEW_CONTACT_REQUIRED.phone });
  const known = (current ?? "").trim().toLowerCase();
  return base.refine((value) => value.toLowerCase() !== known, { error: SAME_CONTACT_MESSAGE });
}

const code = z
  .string()
  .regex(new RegExp(`^\\d{${CODE_LENGTH}}$`), { error: CODE_MESSAGES.incomplete });

export function contactRequestSchema(channel: ContactChannel, current: string | null) {
  return z.object({ contact: newContactSchema(channel, current) });
}

export type ContactRequestInput = { contact: string };
export type ContactRequestValues = { contact: string };

export function contactConfirmSchema(
  channel: ContactChannel,
  current: string | null,
  withContact: boolean,
) {
  return z.object({
    contact: withContact ? newContactSchema(channel, current) : z.string(),
    code,
  });
}

export type ContactConfirmInput = { contact: string; code: string };
export type ContactConfirmValues = { contact: string; code: string };
