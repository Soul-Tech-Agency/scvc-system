import { z } from "zod";

export const SECTOR_NAME_MAX = 80;

export const SECTOR_MESSAGES = {
  kind: "Escolha o tipo.",
  name: "Informe o nome.",
  field: "Escolha o talhão.",
};

export const costCenterSchema = z
  .object({
    kind: z.string().min(1, { error: SECTOR_MESSAGES.kind }),
    name: z.string().trim().max(SECTOR_NAME_MAX),
    field_id: z.string().nullable(),
  })
  .superRefine((values, context) => {
    if (values.kind === "field") {
      if (!values.field_id) context.addIssue({ code: "custom", message: SECTOR_MESSAGES.field, path: ["field_id"], input: "" });
    } else if (values.name === "") {
      context.addIssue({ code: "custom", message: SECTOR_MESSAGES.name, path: ["name"], input: "" });
    }
  });

export type CostCenterInput = z.input<typeof costCenterSchema>;
export type CostCenterValues = z.output<typeof costCenterSchema>;
