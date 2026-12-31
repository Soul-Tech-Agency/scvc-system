import type { components } from "@/lib/api/schema";

type S = components["schemas"];

export const EMPLOYEE_ID = "01960000-0000-7000-8000-000000005e01";
export const PARTNER_ID = "01960000-0000-7000-8000-000000005p01";
export const USER_ID = "01960000-0000-7000-8000-000000005u01";
export const MANAGER_ID = "01960000-0000-7000-8000-000000005m01";

export function anEmployee(
  overrides: Partial<S["EmployeeData"]> = {},
): S["EmployeeData"] {
  return {
    id: EMPLOYEE_ID,
    partner_id: PARTNER_ID,
    partner_name: "José da Silva",
    partner_document: "52998224725",
    kind: "registered",
    user_id: null,
    user_phone: null,
    user_is_member: null,
    user_is_owner: null,
    user_member_since: null,
    user_rehired: null,
    job_title: "Operador de secador",
    admitted_on: "2024-03-01",
    terminated_on: null,
    notes: null,
    status: "active",
    version: 3,
    created_at: "2024-03-01T12:00:00Z",
    deleted_at: null,
    pay_day: null,
    salary: null,
    salary_category_id: null,
    salary_category_name: null,
    salary_due_rule: null,
    salary_starts_month: null,
    salary_informed_paid_month: null,
    expected_to_punch: null,
    cost_center_id: null,
    ...overrides,
  };
}

export function aMark(at: string, overrides: Partial<S["PunchMarkData"]> = {}): S["PunchMarkData"] {
  return { punch_id: `punch-${at}`, at, adjusted: false, to_check: false, ...overrides };
}

export function aPair(entrada: string, saida: string | null, overrides: Partial<S["PairData"]> = {}): S["PairData"] {
  return {
    entrada: aMark(entrada),
    saida: saida ? aMark(saida) : null,
    minutes: saida ? Math.round((Date.parse(saida) - Date.parse(entrada)) / 60_000) : 0,
    long: false,
    in_progress: false,
    incomplete: false,
    without_entrada: false,
    ...overrides,
  };
}

export function aDay(date: string, pairs: S["PairData"][] = [], overrides: Partial<S["SheetDayData"]> = {}): S["SheetDayData"] {
  return {
    date,
    pairs,
    disregarded: [],
    incomplete: false,
    minutes: pairs.reduce((sum, pair) => sum + pair.minutes, 0),
    expected_minutes: null,
    difference_minutes: null,
    situation: null,
    absence_id: null,
    ...overrides,
  };
}

export const OCT_16_PAIRS = [
  aPair("2026-10-16T10:58:00Z", "2026-10-16T14:30:00Z"),
  aPair("2026-10-16T16:00:00Z", "2026-10-16T20:32:00Z"),
];

export function aSheet(overrides: Partial<S["TimeSheetData"]> = {}): S["TimeSheetData"] {
  const days = overrides.days ?? [aDay("2026-10-16", OCT_16_PAIRS)];
  return {
    month: "2026-10",
    employee_id: EMPLOYEE_ID,
    employee_name: "José da Silva",
    employee_document: "52998224725",
    employee_kind: "registered",
    job_title: "Operador de secador",
    admitted_on: "2024-03-01",
    company_name: "Cerealista Boa Safra",
    company_document: "11222333000181",
    closing: null,
    days,
    days_with_punches: days.filter((day) => day.pairs.length > 0).length,
    total_minutes: days.reduce((sum, day) => sum + day.minutes, 0),
    roles_to_check_refuse: true,
    absences: [],
    totals: null,
    ...overrides,
  };
}

export const OCTOBER_ABSENCES: S["AbsenceData"][] = [
  { id: "absence-1", kind: "justified_absence", starts_on: "2026-10-14", ends_on: "2026-10-14" },
  { id: "absence-2", kind: "day_off", starts_on: "2026-10-17", ends_on: "2026-10-17" },
  { id: "absence-3", kind: "vacation", starts_on: "2026-10-19", ends_on: "2026-10-30" },
];

const WEEK_MINUTES = [0, 480, 480, 480, 480, 480, 240];

function aComparedDay(date: string): S["SheetDayData"] {
  const absence = OCTOBER_ABSENCES.find(({ starts_on, ends_on }) => starts_on <= date && date <= ends_on);
  const holiday = date === "2026-10-12";
  const missing = date === "2026-10-13";
  const week = WEEK_MINUTES[new Date(`${date}T12:00:00Z`).getUTCDay()];
  const expected = holiday || absence?.kind === "day_off" || absence?.kind === "vacation" ? 0 : week;
  const worked = holiday ? 300 : absence || missing ? 0 : week;
  const usual = worked > 0 ? [aPair(`${date}T11:00:00Z`, `${date}T${11 + worked / 60}:00:00Z`)] : [];
  const day = aDay(date, date === "2026-10-16" ? OCT_16_PAIRS : usual, {
    expected_minutes: expected,
    situation: absence?.kind ?? (holiday ? "holiday" : missing ? "missing" : null),
    absence_id: absence?.id ?? null,
  });
  return { ...day, difference_minutes: day.minutes - expected };
}

export function aComparedSheet(overrides: Partial<S["TimeSheetData"]> = {}): S["TimeSheetData"] {
  return aSheet({
    days: Array.from({ length: 31 }, (_, index) => aComparedDay(`2026-10-${String(index + 1).padStart(2, "0")}`)),
    absences: OCTOBER_ABSENCES,
    totals: {
      until: "2026-10-31",
      hours: { expected_minutes: 6_000, worked_minutes: 5_344, difference_minutes: -656, from: "2026-10-01" },
      situations: [
        { situation: "holiday", days: 1 },
        { situation: "day_off", days: 1 },
        { situation: "vacation", days: 12 },
        { situation: "justified_absence", days: 1 },
        { situation: "missing", days: 1 },
      ],
    },
    ...overrides,
  });
}

export function aClosing(overrides: Partial<S["ClosingData"]> = {}): S["ClosingData"] {
  return {
    id: "closing-1",
    employee_id: EMPLOYEE_ID,
    month: "2026-09",
    signed_on: "2026-10-03",
    closed_by: MANAGER_ID,
    closed_by_name: "Ana Souza",
    created_at: "2026-10-03T13:12:00Z",
    reopened_at: null,
    reopened_by: null,
    reopened_by_name: null,
    reopen_reason: null,
    ...overrides,
  };
}

export function aPunch(id: string, punchedAt: string, overrides: Partial<S["TimePunchData"]> = {}): S["TimePunchData"] {
  return {
    id,
    employee_id: EMPLOYEE_ID,
    punched_at: punchedAt,
    origin: "employee",
    adjusted: false,
    adjustments: [],
    chosen_role: null,
    role_check: null,
    disregarded: false,
    created_at: punchedAt,
    version: 1,
    ...overrides,
  };
}

export function anAdjustment(overrides: Partial<S["AdjustmentData"]> = {}): S["AdjustmentData"] {
  return {
    id: "adjustment-1",
    kind: "change",
    before: "2026-10-16T10:58:00Z",
    after: "2026-10-16T10:50:00Z",
    reason: "Relógio do celular atrasado",
    adjusted_by: MANAGER_ID,
    adjusted_by_name: "Ana Souza",
    created_at: "2026-10-17T17:32:00Z",
    ...overrides,
  };
}

export function aDayEmployee(overrides: Partial<S["DayEmployeeData"]> = {}): S["DayEmployeeData"] {
  const pairs = overrides.pairs ?? OCT_16_PAIRS;
  return {
    employee_id: EMPLOYEE_ID,
    employee_name: "José da Silva",
    kind: "registered",
    pairs,
    disregarded: [],
    minutes: pairs.reduce((sum, pair) => sum + pair.minutes, 0),
    situation: null,
    ...overrides,
  };
}
