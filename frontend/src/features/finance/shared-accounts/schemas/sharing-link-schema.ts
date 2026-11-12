import { z } from "zod";

export const SHARING_LINK_MESSAGES = {
  company: "Escolha a companhia.",
} as const;

export const sharingLinkSchema = z.object({
  company_id: z.string().nullable().pipe(z.string({ error: SHARING_LINK_MESSAGES.company })),
});

export type SharingLinkInput = z.input<typeof sharingLinkSchema>;
export type SharingLinkValues = z.output<typeof sharingLinkSchema>;
