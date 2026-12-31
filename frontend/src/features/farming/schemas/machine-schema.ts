import { z } from "zod";

import { NAME_MAX_LENGTH, nameSchema } from "@/lib/form-schemas";

import { MACHINE_KINDS, type MachineKind } from "../lib/labels";

export const MACHINE_MESSAGES = {
  name: "Informe o nome da máquina.",
  kind: "Escolha o tipo da máquina.",
  identification: "Use no máximo 200 caracteres.",
};

export const machineSchema = z.object({
  name: nameSchema({ requiredMessage: MACHINE_MESSAGES.name }),
  kind: z.string().transform((value, context): MachineKind => {
    const kind = MACHINE_KINDS.find((option) => option === value);
    if (kind) return kind;
    context.addIssue({ code: "custom", message: MACHINE_MESSAGES.kind, input: value });
    return z.NEVER;
  }),
  identification: z
    .string()
    .trim()
    .max(NAME_MAX_LENGTH, MACHINE_MESSAGES.identification)
    .transform((value) => value || null),
});

export type MachineInput = z.input<typeof machineSchema>;
export type MachineValues = z.output<typeof machineSchema>;
