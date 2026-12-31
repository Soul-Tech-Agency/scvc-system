import { z } from "zod";

import type { PartnerPersonKind } from "../api/partners";

import {
  nameSchema,
  optionalDocumentSchema,
  optionalAddressSchema,
  phoneSchema,
} from "@/lib/form-schemas";
import { onlyDigits } from "@/lib/masks";
import { PARTNER_TYPES, type PartnerType } from "@/lib/records/partners";

export const STATE_REGISTRATION_EXEMPT = "ISENTO";
export const STATE_REGISTRATION_MAX_DIGITS = 14;

export const PERSON_KINDS = ["individual", "company"] as const satisfies readonly PartnerPersonKind[];

export const PARTNER_FORM_TYPES: readonly PartnerType[] = [...PARTNER_TYPES, "supplier", "employee"];

export const MAX_PARTNER_PHONES = 5;
export const PHONE_LABEL_MAX = 30;

export const PARTNER_MESSAGES = {
  name: "Informe o nome.",
  types: "Escolha pelo menos um tipo.",
  stateRegistration: "Use só números ou escreva ISENTO.",
  personKind: "Informe se é pessoa física ou jurídica.",
  phonesMax: "Um parceiro pode ter até 5 telefones.",
  phoneDuplicate: "Este telefone já está na lista.",
  mainRequired: "Escolha qual telefone é o principal.",
  mainOnlyOne: "Marque só um telefone como principal.",
  labelTooLong: "O rótulo do telefone deve ter no máximo 30 caracteres.",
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

export function isPartnerType(value: unknown): value is PartnerType {
  return typeof value === "string" && (PARTNER_FORM_TYPES as readonly string[]).includes(value);
}

const phoneRowSchema = z.object({
  phone: phoneSchema(),
  label: z.string().max(PHONE_LABEL_MAX, { error: PARTNER_MESSAGES.labelTooLong }).nullable(),
  is_main: z.boolean(),
});

export type PhoneRow = z.input<typeof phoneRowSchema>;

export function withSingleMain(rows: PhoneRow[]): PhoneRow[] {
  const [only] = rows;
  return rows.length === 1 && only ? [{ ...only, is_main: true }] : rows;
}

const phonesSchema = z
  .array(phoneRowSchema)
  .max(MAX_PARTNER_PHONES, { error: PARTNER_MESSAGES.phonesMax })
  .transform(withSingleMain)
  .superRefine((rows, context) => {
    const seen = new Set<string>();
    rows.forEach((row, index) => {
      if (row.phone !== "" && seen.has(row.phone)) {
        context.addIssue({ code: "custom", message: PARTNER_MESSAGES.phoneDuplicate, path: [index, "phone"] });
      }
      seen.add(row.phone);
    });
    const mains = rows.filter((row) => row.is_main).length;
    if (rows.length > 0 && mains === 0) context.addIssue({ code: "custom", message: PARTNER_MESSAGES.mainRequired });
    if (mains > 1) context.addIssue({ code: "custom", message: PARTNER_MESSAGES.mainOnlyOne });
  });

export const partnerSchema = z
  .object({
  name: nameSchema({ requiredMessage: PARTNER_MESSAGES.name }),
  document: optionalDocumentSchema(),
  person_kind: z.enum(PERSON_KINDS).nullable(),
  phones: phonesSchema,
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
  })
  .refine((values) => !(values.document === null && values.person_kind === null), {
    path: ["person_kind"],
    error: PARTNER_MESSAGES.personKind,
    when: () => true,
  });

export type PartnerInput = z.input<typeof partnerSchema>;
export type PartnerValues = z.output<typeof partnerSchema>;
