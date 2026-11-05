import { z } from "zod";

import { dateSchema, documentSchema, nameSchema, optionalPhoneSchema, phoneSchema } from "@/lib/form-schemas";

export const TEXT_MAX_LENGTH = 200;
const REASON_MIN_LENGTH = 3;
const TIME = /^([01]\d|2[0-3]):[0-5]\d$/;

export function textLength(text: string): number {
  return [...text.trim()].length;
}

function limitedText(requiredMessage: string | null, minLength = 1) {
  return z.string().transform((raw, context) => {
    const value = raw.trim();
    const length = textLength(value);
    const message =
      length === 0 || length < minLength
        ? requiredMessage
        : length > TEXT_MAX_LENGTH
          ? "Use no máximo 200 caracteres."
          : null;
    if (length === 0 && requiredMessage === null) return null;
    if (message) {
      context.addIssue({ code: "custom", message, input: raw });
      return z.NEVER;
    }
    return value;
  });
}

export function reasonSchema(requiredMessage = "Informe o motivo do ajuste.") {
  return limitedText(requiredMessage, REASON_MIN_LENGTH).pipe(z.string());
}

function notFuture(today: () => string, message: string) {
  return (value: string, context: z.RefinementCtx) => {
    if (value > today()) context.addIssue({ code: "custom", message, input: value });
  };
}

export function employeeSchema({ dayLaborer, found }: { dayLaborer: boolean; found: boolean }) {
  return z.object({
    document: documentSchema({ requiredMessage: "Informe o CPF." }),
    name: found ? z.string() : nameSchema({ requiredMessage: "Informe o nome." }),
    phone: found ? z.string().nullable() : optionalPhoneSchema({ requiredMessage: "Confira o telefone. Exemplo: (14) 99999-9999." }),
    kind: z.enum(["registered", "day_laborer"]),
    job_title: limitedText("Informe a função.").pipe(z.string()),
    admitted_on: dateSchema({
      requiredMessage: dayLaborer ? "Informe a data de início." : "Informe a data de admissão.",
    }),
    notes: limitedText(null),
  });
}

export type EmployeeInput = z.input<ReturnType<typeof employeeSchema>>;
export type EmployeeValues = z.output<ReturnType<typeof employeeSchema>>;

export function employeeEditSchema(dayLaborer: boolean) {
  return z.object({
    job_title: limitedText("Informe a função.").pipe(z.string()),
    admitted_on: dateSchema({ requiredMessage: dayLaborer ? "Informe a data de início." : "Informe a data de admissão." }),
    notes: limitedText(null),
  });
}

export type EmployeeEditInput = z.input<ReturnType<typeof employeeEditSchema>>;
export type EmployeeEditValues = z.output<ReturnType<typeof employeeEditSchema>>;

export const accessSchema = z.object({
  contact: phoneSchema({ requiredMessage: "Informe o celular com DDD." }),
});

export type AccessInput = z.input<typeof accessSchema>;
export type AccessValues = z.output<typeof accessSchema>;

export const terminateSchema = z.object({
  terminated_on: dateSchema({ requiredMessage: "Informe o último dia de trabalho." }),
});

export type TerminateInput = z.input<typeof terminateSchema>;
export type TerminateValues = z.output<typeof terminateSchema>;

export function closeSchema(today: () => string) {
  return z.object({
    signed_on: dateSchema({ requiredMessage: "Informe a data da assinatura." }).superRefine(
      notFuture(today, "A data não pode ser no futuro."),
    ),
  });
}

export type CloseInput = { signed_on: string };
export type CloseValues = { signed_on: string };

export const reopenSchema = z.object({ reason: reasonSchema("Informe o motivo da reabertura.") });

export type ReopenInput = z.input<typeof reopenSchema>;
export type ReopenValues = z.output<typeof reopenSchema>;

export function punchSchema(today: () => string) {
  return z.object({
    date: dateSchema({ requiredMessage: "Informe a data." }).superRefine(notFuture(today, "A data não pode ser no futuro.")),
    time: z
      .string()
      .trim()
      .superRefine((value, context) => {
        if (value === "") context.addIssue({ code: "custom", message: "Informe a hora.", input: value });
        else if (!TIME.test(value)) context.addIssue({ code: "custom", message: "Hora inválida. Use hh:mm.", input: value });
      }),
    reason: reasonSchema(),
  });
}

export type PunchInput = { date: string; time: string; reason: string };
export type PunchValues = { date: string; time: string; reason: string };

export const disregardSchema = z.object({ date: z.string(), time: z.string(), reason: reasonSchema() });
