import { z } from "zod";

import {
  dateSchema,
  documentSchema,
  moneySchema,
  monthSchema,
  nameSchema,
  optionalPhoneSchema,
  phoneSchema,
  type NumberFieldValue,
} from "@/lib/form-schemas";

import { ABSENCE_KINDS, DAY_MINUTES, parseHours } from "../lib/expected-hours";
import { startsMessage } from "../lib/salary-change";

export const TEXT_MAX_LENGTH = 200;
const LONG_TEXT_MAX_LENGTH = 10_000;
const REASON_MIN_LENGTH = 3;
const TIME = /^([01]\d|2[0-3]):[0-5]\d$/;

export function textLength(text: string): number {
  return [...text.trim()].length;
}

function limitedText(requiredMessage: string | null, minLength = 1, max = LONG_TEXT_MAX_LENGTH) {
  return z.string().transform((raw, context) => {
    const value = raw.trim();
    const length = textLength(value);
    const message =
      length === 0 || length < minLength
        ? requiredMessage
        : length > max
          ? `Use no máximo ${max.toLocaleString("pt-BR")} caracteres.`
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

export type SalaryKind = "registered" | "contractor" | "day_laborer";

export const SALARY_MESSAGES = {
  salaryRequired: "Informe o salário.",
  salaryPositive: "Informe um valor maior que zero.",
  payDay: "Escolha o dia do pagamento.",
  category: "Escolha a categoria.",
};

const PAY_DAY_RANGE = /^(?:[1-9]|1\d|2[0-8])$/;

export function hasSalary(kind: SalaryKind): boolean {
  return kind === "registered" || kind === "contractor";
}

type SalaryInput = { salary: NumberFieldValue; pay_day: string; salary_category_id: string };
export type SalaryValues = { salary: number | null; pay_day: number | null; salary_category_id: string | null };

export function checkSalary(
  kind: SalaryKind,
  input: SalaryInput,
  context: z.RefinementCtx,
  { optionalGroup = false }: { optionalGroup?: boolean } = {},
): SalaryValues {
  const empty: SalaryValues = { salary: null, pay_day: null, salary_category_id: null };
  if (!hasSalary(kind)) return empty;
  const salaryEmpty = input.salary === null;
  const dayEmpty = input.pay_day === "";
  const categoryEmpty = input.salary_category_id === "";
  const untouched = salaryEmpty && (kind === "registered" || dayEmpty) && categoryEmpty;
  if (optionalGroup && untouched) return empty;
  const add = (path: string, message: string) => context.addIssue({ code: "custom", message, path: [path], input: "" });
  let salary: number | null = null;
  const parsed = moneySchema({ requiredMessage: SALARY_MESSAGES.salaryRequired }).safeParse(input.salary);
  if (parsed.success) salary = parsed.data;
  else add("salary", parsed.error.issues[0]?.message ?? SALARY_MESSAGES.salaryRequired);
  let payDay: number | null = null;
  if (kind === "contractor") {
    if (PAY_DAY_RANGE.test(input.pay_day)) payDay = Number(input.pay_day);
    else add("pay_day", SALARY_MESSAGES.payDay);
  }
  if (categoryEmpty) add("salary_category_id", SALARY_MESSAGES.category);
  return { salary, pay_day: payDay, salary_category_id: categoryEmpty ? null : input.salary_category_id };
}

const salaryShape = {
  salary: z.custom<NumberFieldValue>(),
  pay_day: z.string(),
  salary_category_id: z.string(),
  previous_month_paid: z.enum(["paid", "unpaid"]),
  expected_to_punch: z.boolean().nullable(),
  cost_center_id: z.string().nullable(),
};

export function employeeSchema({ dayLaborer, found }: { dayLaborer: boolean; found: boolean }) {
  return z
    .object({
      document: documentSchema({ requiredMessage: "Informe o CPF ou CNPJ." }),
      name: found ? z.string() : nameSchema({ requiredMessage: "Informe o nome." }),
      phone: found
        ? z.string().nullable()
        : optionalPhoneSchema({ requiredMessage: "Confira o telefone. Exemplo: (14) 99999-9999." }),
      kind: z.enum(["registered", "contractor", "day_laborer"]),
      job_title: limitedText("Informe a função.", 1, TEXT_MAX_LENGTH).pipe(z.string()),
      admitted_on: dateSchema({ requiredMessage: dayLaborer ? "Informe a data de início." : "Informe a data de admissão." }),
      notes: limitedText(null),
      ...salaryShape,
    })
    .transform((values, context) => {
      const salary = checkSalary(values.kind, values, context);
      return { ...values, ...salary };
    });
}

export type EmployeeInput = z.input<ReturnType<typeof employeeSchema>>;
export type EmployeeValues = z.output<ReturnType<typeof employeeSchema>>;

export function employeeEditSchema(options: {
  kind: SalaryKind;
  salaryEditable: boolean;
  salarySet: boolean;
  savedSalary?: number | null;
  today?: string;
}) {
  const dayLaborer = options.kind === "day_laborer";
  return z
    .object({
      job_title: limitedText("Informe a função.", 1, TEXT_MAX_LENGTH).pipe(z.string()),
      admitted_on: dateSchema({ requiredMessage: dayLaborer ? "Informe a data de início." : "Informe a data de admissão." }),
      notes: limitedText(null),
      ...salaryShape,
      starts_month: z.string(),
    })
    .transform((values, context) => {
      const salary = options.salaryEditable
        ? checkSalary(options.kind, values, context, { optionalGroup: !options.salarySet })
        : { salary: null, pay_day: null, salary_category_id: null };
      const changing =
        options.salaryEditable && options.salarySet && salary.salary !== null && salary.salary !== options.savedSalary;
      if (changing && options.today) {
        const message = startsMessage(values.starts_month, options.today);
        if (message) context.addIssue({ code: "custom", message, path: ["starts_month"], input: "" });
      }
      return { ...values, ...salary };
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

export const changeKindSchema = z
  .object({
    kind: z.enum(["registered", "contractor", "day_laborer"]),
    starts_on: dateSchema({ requiredMessage: "Informe a partir de quando vale o novo tipo." }),
    salary: salaryShape.salary,
    pay_day: salaryShape.pay_day,
    salary_category_id: salaryShape.salary_category_id,
    previous_month_paid: salaryShape.previous_month_paid,
  })
  .transform((values, context) => ({ ...values, ...checkSalary(values.kind, values, context) }));

export type ChangeKindInput = z.input<typeof changeKindSchema>;
export type ChangeKindValues = z.output<typeof changeKindSchema>;

export function closeSchema(today: () => string, { hasLongDays, hasRolesToCheck }: { hasLongDays: boolean; hasRolesToCheck: boolean }) {
  return z.object({
    signed_on: dateSchema({ requiredMessage: "Informe a data da assinatura." }).superRefine(
      notFuture(today, "A data não pode ser no futuro."),
    ),
    confirm_long_days: z
      .boolean()
      .refine((confirmed) => confirmed || !hasLongDays, "Confira essas jornadas e marque para fechar o mês."),
    confirm_roles_to_check: z
      .boolean()
      .refine((confirmed) => confirmed || !hasRolesToCheck, "Confira as escolhas ou marque para fechar assim mesmo."),
    long_nights: z.array(z.object({ punch_id: z.string(), reason: reasonSchema("Informe o motivo da jornada.") })),
  });
}

export type CloseInput = z.input<ReturnType<typeof closeSchema>>;
export type CloseValues = z.output<ReturnType<typeof closeSchema>>;

export const launchAmountSchema = z.object({
  amount: moneySchema({ requiredMessage: "Informe o valor." }),
  reason: reasonSchema("Informe o motivo da alteração."),
});
export type LaunchAmountInput = z.input<typeof launchAmountSchema>;
export type LaunchAmountValues = z.output<typeof launchAmountSchema>;

export const stopSalarySchema = z.object({
  month: monthSchema(),
  scope: z.enum(["onwards", "only"]),
  reason: reasonSchema("Informe o motivo da parada."),
});
export type StopSalaryInput = z.input<typeof stopSalarySchema>;
export type StopSalaryValues = z.output<typeof stopSalarySchema>;

export const resumeSalarySchema = z.object({ month: monthSchema() });
export type ResumeSalaryInput = z.input<typeof resumeSalarySchema>;
export type ResumeSalaryValues = z.output<typeof resumeSalarySchema>;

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

const hoursSchema = z.string().transform((raw, context) => {
  const minutes = parseHours(raw);
  if (minutes !== null && minutes <= DAY_MINUTES) return minutes;
  const message =
    minutes !== null
      ? "Informe de 0h00 a 24h00 em cada dia."
      : raw.trim() === ""
        ? "Informe as horas (use 0h00 para o dia sem trabalho)."
        : "Use horas e minutos, como 7h30.";
  context.addIssue({ code: "custom", message, input: raw });
  return z.NEVER;
});

export const workScheduleSchema = z.object({
  starts_on: dateSchema({ requiredMessage: "Informe a data." }),
  hours: z.array(hoursSchema),
});

export type WorkScheduleInput = z.input<typeof workScheduleSchema>;
export type WorkScheduleValues = z.output<typeof workScheduleSchema>;

export const absenceSchema = z
  .object({
    kind: z.string().pipe(z.enum(ABSENCE_KINDS, { error: "Escolha o tipo." })),
    starts_on: dateSchema({ requiredMessage: "Informe o primeiro dia." }),
    ends_on: dateSchema({ requiredMessage: "Informe o último dia." }),
  })
  .superRefine(({ starts_on, ends_on }, context) => {
    if (ends_on >= starts_on) return;
    context.addIssue({ code: "custom", message: "O último dia não pode ser antes do primeiro.", path: ["ends_on"], input: ends_on });
  });

export type AbsenceInput = z.input<typeof absenceSchema>;
export type AbsenceValues = z.output<typeof absenceSchema>;
