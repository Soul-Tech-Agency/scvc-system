import { z } from "zod";

import {
  documentSchema,
  nameSchema,
  optionalAddressSchema,
  phoneSchema,
} from "@/lib/form-schemas";
import { onlyDigits } from "@/lib/masks";
import { PARTNER_TYPES, type PartnerType } from "@/lib/records/partners";

export const STATE_REGISTRATION_EXEMPT = "ISENTO";
export const STATE_REGISTRATION_MAX_DIGITS = 14;

export const PARTNER_MESSAGES = {
  name: "Informe o nome.",
  types: "Escolha pelo menos um tipo.",
  stateRegistration: "Use só números ou escreva ISENTO.",
};

const STATE_REGISTRATION = new RegExp(`^\\d{1,${STATE_REGISTRATION_MAX_DIGITS}}$`);

export function typedStateRegistration(text: string): string {
  const upper = text.toUpperCase();
  const letters = upper.replace(/[^A-Z]/g, "");
  const digits = onlyDigits(upper);
  if (letters !== "" && digits === "" && STATE_REGISTRATION_EXEMPT.startsWith(letters)) {
    return letters;
  }
  return digits.slice(0, STATE_REGISTRATION_MAX_DIGITS);
}

function isPartnerType(value: unknown): value is PartnerType {
  return typeof value === "string" && (PARTNER_TYPES as readonly string[]).includes(value);
}

export const partnerSchema = z.object({
  name: nameSchema({ requiredMessage: PARTNER_MESSAGES.name }),
  document: documentSchema(),
  phone: phoneSchema(),
  types: z
    .array(z.custom<PartnerType>(isPartnerType))
    .min(1, { error: PARTNER_MESSAGES.types }),
  state_registration: z.string().transform((raw, context) => {
    const value = raw.trim().toUpperCase();
    if (value === "") return null;
    if (value === STATE_REGISTRATION_EXEMPT || STATE_REGISTRATION.test(value)) return value;
    context.addIssue({ code: "custom", message: PARTNER_MESSAGES.stateRegistration, input: raw });
    return z.NEVER;
  }),
  exempt: z.boolean(),
  address: optionalAddressSchema(),
});

export type PartnerInput = z.input<typeof partnerSchema>;
export type PartnerValues = z.output<typeof partnerSchema>;
