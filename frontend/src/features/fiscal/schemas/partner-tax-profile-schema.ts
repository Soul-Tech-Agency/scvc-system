import { z } from "zod";

export const AUTOMATIC_PROFILE = "__automatico__";

export const PARTNER_PROFILE_MESSAGES = {
  profile: "Escolha o perfil.",
} as const;

export const partnerTaxProfileSchema = z.object({
  profile: z
    .string()
    .nullable()
    .transform((raw, context) => {
      if (raw === null || raw === "") {
        context.addIssue({ code: "custom", message: PARTNER_PROFILE_MESSAGES.profile, input: raw });
        return z.NEVER;
      }
      return raw === AUTOMATIC_PROFILE ? null : raw;
    }),
});

export type PartnerTaxProfileInput = z.input<typeof partnerTaxProfileSchema>;
export type PartnerTaxProfileValues = z.output<typeof partnerTaxProfileSchema>;
