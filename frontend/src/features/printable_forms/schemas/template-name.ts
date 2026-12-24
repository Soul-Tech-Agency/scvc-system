import { z } from "zod";

export const NAME_REQUIRED = "Informe o nome do modelo.";
export const DEFAULT_NAME_MAX = 60;

export function nameTooLong(max: number): string {
  return `O nome pode ter no máximo ${max} caracteres.`;
}

export function templateNameSchema(max = DEFAULT_NAME_MAX) {
  return z.object({
    name: z
      .string()
      .trim()
      .min(1, NAME_REQUIRED)
      .refine((value) => Array.from(value).length <= max, nameTooLong(max)),
  });
}

export type TemplateNameInput = z.input<ReturnType<typeof templateNameSchema>>;
export type TemplateNameValues = z.output<ReturnType<typeof templateNameSchema>>;
