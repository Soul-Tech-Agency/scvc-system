import { z } from "zod";

import { moneySchema, type NumberFieldValue } from "@/lib/form-schemas";
import { isYearMonth } from "@/lib/month";

import type { RunType } from "../api/types";
import { RUN_TYPES } from "../lib/labels";
import { parseHours, parseReference, type EmployeeInput, type LineInput } from "../lib/run-form";

export const RUN_MESSAGES = {
  month: "Informe o mês.",
  runType: "Escolha o tipo.",
  label: "Informe a identificação da folha.",
  totals: "Informe os três totais do contador.",
  reason: "Informe o motivo da correção.",
  reasonLong: "Use no máximo 10.000 caracteres.",
  employee: "Escolha o funcionário.",
  employeeRepeated: "Este funcionário já está na folha.",
  employees: "Adicione pelo menos um funcionário.",
  jobTitle: "Informe o cargo.",
  baseSalary: "Informe o salário base.",
  hours: "Informe as horas por mês.",
  hoursFormat: "Use horas com até 2 casas decimais, maior que zero.",
  rubric: "Escolha a rubrica.",
  reference: "Use um número com até 3 casas decimais.",
  amount: "Informe o valor.",
  base: "Informe a base.",
  lines: "Adicione pelo menos uma rubrica.",
};

export const REASON_MAX = 10_000;
export const JOB_TITLE_MAX = 60;
export const LABELLED_TYPES: readonly RunType[] = ["vacation", "termination"];

const reportedMoney = moneySchema({ positive: false, requiredMessage: RUN_MESSAGES.totals });
const baseMoney = moneySchema({ positive: false, requiredMessage: RUN_MESSAGES.base });

const lineSchema = z
  .custom<LineInput>()
  .transform((line, context) => {
    let ok = true;
    if (!line.rubric_id) {
      context.addIssue({ code: "custom", path: ["rubric_id"], message: RUN_MESSAGES.rubric });
      ok = false;
    }
    const reference = parseReference(line.reference);
    if (line.reference.trim() !== "" && reference === null) {
      context.addIssue({ code: "custom", path: ["reference"], message: RUN_MESSAGES.reference });
      ok = false;
    }
    const amount = moneySchema({ requiredMessage: RUN_MESSAGES.amount }).safeParse(line.amount);
    if (!amount.success) {
      context.addIssue({ code: "custom", path: ["amount"], message: amount.error.issues[0]?.message ?? RUN_MESSAGES.amount });
      ok = false;
    }
    if (!ok || !line.rubric_id || !amount.success) return z.NEVER;
    return { rubric_id: line.rubric_id, reference, amount: amount.data };
  });

function money(
  value: NumberFieldValue,
  schema: typeof baseMoney,
  path: (string | number)[],
  context: z.RefinementCtx,
): number | null {
  const result = schema.safeParse(value);
  if (result.success) return result.data;
  context.addIssue({ code: "custom", path, message: result.error.issues[0]?.message ?? RUN_MESSAGES.base });
  return null;
}

const employeeSchema = z.custom<EmployeeInput>().transform((employee, context) => {
  let ok = true;
  if (!employee.employee_id) {
    context.addIssue({ code: "custom", path: ["employee_id"], message: RUN_MESSAGES.employee });
    ok = false;
  }
  const jobTitle = employee.job_title === null ? null : employee.job_title.trim();
  if (jobTitle === "") {
    context.addIssue({ code: "custom", path: ["job_title"], message: RUN_MESSAGES.jobTitle });
    ok = false;
  }
  const salary = moneySchema({ requiredMessage: RUN_MESSAGES.baseSalary }).safeParse(employee.base_salary);
  if (!salary.success) {
    context.addIssue({ code: "custom", path: ["base_salary"], message: salary.error.issues[0]?.message ?? RUN_MESSAGES.baseSalary });
    ok = false;
  }
  const hours = parseHours(employee.monthly_hours);
  if (employee.monthly_hours.trim() === "") {
    context.addIssue({ code: "custom", path: ["monthly_hours"], message: RUN_MESSAGES.hours });
    ok = false;
  } else if (hours === null || hours <= 0) {
    context.addIssue({ code: "custom", path: ["monthly_hours"], message: RUN_MESSAGES.hoursFormat });
    ok = false;
  }
  const inss = money(employee.inss_base, baseMoney, ["inss_base"], context);
  const fgts = money(employee.fgts_base, baseMoney, ["fgts_base"], context);
  const fgtsAmount = money(employee.fgts_amount, baseMoney, ["fgts_amount"], context);
  const irrf = money(employee.irrf_base, baseMoney, ["irrf_base"], context);
  if (employee.lines.length === 0) {
    context.addIssue({ code: "custom", path: ["lines"], message: RUN_MESSAGES.lines });
    ok = false;
  }
  const lines = employee.lines.map((line, index) => {
    const result = lineSchema.safeParse(line);
    if (result.success) return result.data;
    for (const issue of result.error.issues) {
      context.addIssue({ code: "custom", path: ["lines", index, ...issue.path.map(String)], message: issue.message });
    }
    ok = false;
    return null;
  });
  if (
    !ok ||
    !employee.employee_id ||
    !salary.success ||
    hours === null ||
    inss === null ||
    fgts === null ||
    fgtsAmount === null ||
    irrf === null ||
    lines.some((line) => line === null)
  ) {
    return z.NEVER;
  }
  return {
    employee_id: employee.employee_id,
    job_title: jobTitle,
    base_salary: salary.data,
    monthly_hours: hours,
    inss_base: inss,
    fgts_base: fgts,
    fgts_amount: fgtsAmount,
    irrf_base: irrf,
    lines: lines.filter((line) => line !== null),
  };
});

export function runSchema({ correcting, baseEmployeeIds = [] }: { correcting: boolean; baseEmployeeIds?: readonly string[] }) {
  const base = new Set(baseEmployeeIds);
  return z
    .object({
      competence: z.string().refine(isYearMonth, { error: RUN_MESSAGES.month }),
      run_type: z
        .string()
        .refine((value) => (RUN_TYPES as readonly string[]).includes(value), { error: RUN_MESSAGES.runType })
        .transform((value) => value as RunType),
      label: z.string().trim().max(120),
      reported: z.object({ earnings: reportedMoney, deductions: reportedMoney, net: reportedMoney }),
      reason: z
        .string()
        .trim()
        .max(REASON_MAX, { error: RUN_MESSAGES.reasonLong })
        .refine((value) => !correcting || value !== "", { error: RUN_MESSAGES.reason }),
      employees: z
        .array(employeeSchema)
        .min(1, { error: RUN_MESSAGES.employees })
        .superRefine((employees, context) => {
          const seen = new Set<string>();
          employees.forEach((employee, index) => {
            if (employee.job_title === null && !base.has(employee.employee_id)) {
              context.addIssue({ code: "custom", path: [index, "job_title"], message: RUN_MESSAGES.jobTitle });
            }
            if (seen.has(employee.employee_id)) {
              context.addIssue({ code: "custom", path: [index, "employee_id"], message: RUN_MESSAGES.employeeRepeated });
            }
            seen.add(employee.employee_id);
          });
        }),
    })
    .refine((values) => correcting || !LABELLED_TYPES.includes(values.run_type) || values.label.trim() !== "", {
      path: ["label"],
      error: RUN_MESSAGES.label,
      when: (payload) => {
        const value = payload.value as { run_type?: unknown; label?: unknown };
        return typeof value.run_type === "string" && typeof value.label === "string";
      },
    });
}

export type RunFormInput = {
  competence: string;
  run_type: string;
  label: string;
  reported: { earnings: NumberFieldValue; deductions: NumberFieldValue; net: NumberFieldValue };
  reason: string;
  employees: EmployeeInput[];
};

export type RunFormValues = z.output<ReturnType<typeof runSchema>>;
