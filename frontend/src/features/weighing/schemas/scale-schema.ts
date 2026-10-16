import { z } from "zod";

export const SCALE_NAME_MAX_LENGTH = 200;

export const SCALE_MESSAGES = {
  nameRequired: "Informe o nome da balança.",
  nameTooLong: "Use no máximo 200 caracteres.",
  responsibleRequired: "Escolha o responsável.",
};

export const scaleSchema = z.object({
  name: z.string().transform((raw, context) => {
    const value = raw.trim();
    if (value === "") {
      context.addIssue({ code: "custom", message: SCALE_MESSAGES.nameRequired, input: raw });
      return z.NEVER;
    }
    if ([...value].length > SCALE_NAME_MAX_LENGTH) {
      context.addIssue({ code: "custom", message: SCALE_MESSAGES.nameTooLong, input: raw });
      return z.NEVER;
    }
    return value;
  }),
  responsible_user_id: z
    .string()
    .nullable()
    .transform((value, context) => {
      if (!value) {
        context.addIssue({ code: "custom", message: SCALE_MESSAGES.responsibleRequired, input: value });
        return z.NEVER;
      }
      return value;
    }),
});

export type ScaleFormInput = z.input<typeof scaleSchema>;
export type ScaleFormValues = z.output<typeof scaleSchema>;
