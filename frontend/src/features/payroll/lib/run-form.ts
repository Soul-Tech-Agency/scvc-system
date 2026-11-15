import type { NumberFieldValue } from "@/lib/form-schemas";

import type {
  DraftEmployeeData,
  RubricNature,
  RunData,
  RunEmployeeBody,
  RunEmployeeData,
  TotalsData,
} from "../api/types";

export const DEFAULT_HOURS = 22_000;

export type LineInput = { rubric_id: string | null; reference: string; amount: NumberFieldValue };

export type EmployeeInput = {
  employee_id: string | null;
  employee_name: string | null;
  employee_purged: boolean;
  job_title: string | null;
  base_salary: NumberFieldValue;
  monthly_hours: string;
  inss_base: NumberFieldValue;
  fgts_base: NumberFieldValue;
  fgts_amount: NumberFieldValue;
  irrf_base: NumberFieldValue;
  lines: LineInput[];
};

function scaled(text: string, decimals: number): number | null {
  const match = /^(\d+)(?:[.,](\d*))?$/.exec(text.trim().replace(/\s?h$/, ""));
  if (!match) return null;
  const fraction = match[2] ?? "";
  if (fraction.length > decimals) return null;
  const value = Number(`${match[1]}${fraction.padEnd(decimals, "0")}`);
  return Number.isSafeInteger(value) ? value : null;
}

function scaledText(value: number, decimals: number): string {
  const factor = 10 ** decimals;
  const whole = Math.floor(value / factor);
  const fraction = String(value % factor).padStart(decimals, "0");
  return `${whole},${fraction}`;
}

export function parseHours(text: string): number | null {
  return scaled(text, 2);
}

export function hoursText(hundredths: number): string {
  return scaledText(hundredths, 2);
}

export function parseReference(text: string): number | null {
  if (text.trim() === "") return null;
  return scaled(text, 3);
}

export function referenceText(thousandths: number | null): string {
  if (thousandths === null) return "";
  return scaledText(thousandths, 3).replace(/0+$/, "").replace(/,$/, "");
}

export function emptyLine(): LineInput {
  return { rubric_id: null, reference: "", amount: null };
}

export function employeeFromDraft(draft: DraftEmployeeData): EmployeeInput {
  return {
    employee_id: draft.employee_id,
    employee_name: draft.employee_name,
    employee_purged: draft.employee_purged,
    job_title: draft.job_title,
    base_salary: draft.base_salary,
    monthly_hours: hoursText(draft.monthly_hours ?? DEFAULT_HOURS),
    inss_base: null,
    fgts_base: null,
    fgts_amount: null,
    irrf_base: null,
    lines: [emptyLine()],
  };
}

export function blankEmployee(): EmployeeInput {
  return {
    employee_id: null,
    employee_name: null,
    employee_purged: false,
    job_title: "",
    base_salary: null,
    monthly_hours: hoursText(DEFAULT_HOURS),
    inss_base: null,
    fgts_base: null,
    fgts_amount: null,
    irrf_base: null,
    lines: [emptyLine()],
  };
}

export function employeeFromRun(employee: RunEmployeeData): EmployeeInput {
  return {
    employee_id: employee.employee_id,
    employee_name: employee.employee_name,
    employee_purged: employee.employee_purged,
    job_title: employee.job_title,
    base_salary: employee.base_salary,
    monthly_hours: hoursText(employee.monthly_hours),
    inss_base: employee.inss_base,
    fgts_base: employee.fgts_base,
    fgts_amount: employee.fgts_amount,
    irrf_base: employee.irrf_base,
    lines: [...employee.lines]
      .sort((a, b) => a.position - b.position)
      .map((line) => ({ rubric_id: line.rubric_id, reference: referenceText(line.reference), amount: line.amount })),
  };
}

export type EmployeeValues = {
  employee_id: string;
  job_title: string | null;
  base_salary: number;
  monthly_hours: number;
  inss_base: number;
  fgts_base: number;
  fgts_amount: number;
  irrf_base: number;
  lines: { rubric_id: string; reference: number | null; amount: number }[];
};

export function employeeBody(employee: EmployeeValues): RunEmployeeBody {
  return {
    employee_id: employee.employee_id,
    job_title: employee.job_title,
    base_salary: employee.base_salary,
    monthly_hours: employee.monthly_hours,
    inss_base: employee.inss_base,
    fgts_base: employee.fgts_base,
    fgts_amount: employee.fgts_amount,
    irrf_base: employee.irrf_base,
    lines: employee.lines.map((line) => ({ rubric_id: line.rubric_id, reference: line.reference, amount: line.amount })),
  };
}

function amountOf(value: NumberFieldValue | undefined): number {
  return typeof value === "number" ? value : 0;
}

export function totalsOf(
  lines: readonly { rubric_id?: string | null; amount?: NumberFieldValue }[],
  natureOf: (rubricId: string) => RubricNature | null,
): TotalsData {
  let earnings = 0;
  let deductions = 0;
  for (const line of lines) {
    const nature = line.rubric_id ? natureOf(line.rubric_id) : null;
    if (nature === "earning") earnings += amountOf(line.amount);
    if (nature === "deduction") deductions += amountOf(line.amount);
  }
  return { earnings, deductions, net: earnings - deductions };
}

export function sumTotals(all: readonly TotalsData[]): TotalsData {
  return all.reduce(
    (sum, each) => ({
      earnings: sum.earnings + each.earnings,
      deductions: sum.deductions + each.deductions,
      net: sum.net + each.net,
    }),
    { earnings: 0, deductions: 0, net: 0 },
  );
}

export function correctable(run: RunData): boolean {
  return !run.void && run.number === run.current_number;
}
