import { z } from "zod";

import { LONG_TEXT_MAX, LONG_TOO_LONG, TEXT_MAX, TOO_LONG } from "../lib/labels";

export const SECTOR_MESSAGES = {
  nameRequired: "Informe o nome do setor.",
  areaRequired: "Escolha uma área ativa.",
  caretakersMax: "Escolha no máximo 3 responsáveis pelo setor.",
  frequency: "Informe de quantos em quantos dias o setor é vistoriado.",
};

export const AREA_NAME_REQUIRED = "Informe o nome da área.";
export const MAX_CARETAKERS = 3;
export const MAX_FREQUENCY = 365;

export function requiredText(message: string) {
  return z.string().transform((raw, context) => {
    const value = raw.trim();
    if (value === "") {
      context.addIssue({ code: "custom", message, input: raw });
      return z.NEVER;
    }
    if ([...value].length > TEXT_MAX) {
      context.addIssue({ code: "custom", message: TOO_LONG, input: raw });
      return z.NEVER;
    }
    return value;
  });
}

export const areaNameSchema = z.object({ name: requiredText(AREA_NAME_REQUIRED) });

export type AreaNameInput = z.input<typeof areaNameSchema>;
export type AreaNameValues = z.output<typeof areaNameSchema>;

export const sectorSchema = z.object({
  name: requiredText(SECTOR_MESSAGES.nameRequired),
  area_id: z
    .string()
    .nullable()
    .transform((value, context) => {
      if (!value) {
        context.addIssue({ code: "custom", message: SECTOR_MESSAGES.areaRequired, input: value });
        return z.NEVER;
      }
      return value;
    }),
  caretakers: z.array(z.object({ kind: z.enum(["member", "employee"]), id: z.string() })).max(MAX_CARETAKERS, SECTOR_MESSAGES.caretakersMax),
  what_to_look_at: z
    .string()
    .transform((raw) => raw.trim())
    .refine((value) => [...value].length <= LONG_TEXT_MAX, LONG_TOO_LONG)
    .transform((value) => (value === "" ? null : value)),
  frequency_days: z.string().transform((raw, context) => {
    const value = raw.trim();
    const days = /^\d+$/.test(value) ? Number(value) : NaN;
    if (!Number.isInteger(days) || days < 1 || days > MAX_FREQUENCY) {
      context.addIssue({ code: "custom", message: SECTOR_MESSAGES.frequency, input: raw });
      return z.NEVER;
    }
    return days;
  }),
});

export type SectorFormInput = z.input<typeof sectorSchema>;
export type SectorFormValues = z.output<typeof sectorSchema>;
