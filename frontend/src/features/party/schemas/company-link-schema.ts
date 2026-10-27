import { z } from "zod";

export const COMPANY_LINK_MESSAGES = {
  farm: "Escolha a fazenda.",
  partner: "Escolha o cadastro da fazenda.",
} as const;

const required = (message: string) => z.string().nullable().pipe(z.string({ error: message }));

export const companyLinkSchema = z.object({
  farm_company_id: required(COMPANY_LINK_MESSAGES.farm),
  partner_id: required(COMPANY_LINK_MESSAGES.partner),
});

export type CompanyLinkInput = z.input<typeof companyLinkSchema>;
export type CompanyLinkValues = z.output<typeof companyLinkSchema>;
