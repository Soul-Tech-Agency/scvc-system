import type { components } from "@/lib/api/schema";

type AreaData = components["schemas"]["AreaData"];
type SectorData = components["schemas"]["SectorData"];
type TaskData = components["schemas"]["TaskData"];
type PersonData = components["schemas"]["PersonData"];
type ObservationData = components["schemas"]["ObservationData"];
type FiguresData = components["schemas"]["FiguresData"];
type TaskSummaryData = components["schemas"]["TaskSummaryData"];

export const ME_ID = "01960000-0000-7000-8000-000000000001";
export const JOAO_ID = "01960000-0000-7000-8000-000000000002";
export const PEDRO_ID = "01960000-0000-7000-8000-000000000003";
export const AREA_ID = "01960000-0000-7000-8000-00000000a001";
export const SECTOR_ID = "01960000-0000-7000-8000-00000000b001";
export const TASK_ID = "01960000-0000-7000-8000-00000000c001";
export const OBSERVATION_ID = "01960000-0000-7000-8000-00000000d001";

export function aPerson(overrides: Partial<PersonData> = {}): PersonData {
  return { user_id: JOAO_ID, name: "João Silva", member: true, ...overrides };
}

export const ANA = aPerson({ user_id: ME_ID, name: "Ana Souza" });
export const JOAO = aPerson();
export const PEDRO = aPerson({ user_id: PEDRO_ID, name: "Pedro Lima" });

export function anArea(overrides: Partial<AreaData> = {}): AreaData {
  return {
    id: AREA_ID,
    name: "Silos e Armazenagem",
    created_at: "2026-10-01T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aSector(overrides: Partial<SectorData> = {}): SectorData {
  return {
    id: SECTOR_ID,
    name: "Moega",
    area: { id: AREA_ID, name: "Silos e Armazenagem" },
    caretakers: [JOAO],
    what_to_look_at: "Grelha, lâmpadas e limpeza",
    frequency_days: 1,
    created_at: "2026-10-01T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aTask(overrides: Partial<TaskData> = {}): TaskData {
  return {
    id: TASK_ID,
    number: 12,
    title: "Trocar lâmpada da moega",
    description: null,
    notes: null,
    area: { id: AREA_ID, name: "Silos e Armazenagem" },
    sector: null,
    requester: ANA,
    responsibles: [JOAO, PEDRO],
    priority: "high",
    deadline: "2026-10-20",
    status: "to_do",
    situation: "on_schedule",
    days_late: null,
    concluded_on: null,
    cancel_reason: null,
    origin: { kind: "manual", observation_id: null },
    created_at: "2026-10-17T11:00:00Z",
    ...overrides,
  };
}

export function anObservation(overrides: Partial<ObservationData> = {}): ObservationData {
  return {
    id: OBSERVATION_ID,
    date: "2026-10-17",
    sector: { id: SECTOR_ID, name: "Moega", area: { id: AREA_ID, name: "Silos e Armazenagem" } },
    point: "telhado",
    situation: "moderate",
    text: "Goteira sobre os sacos de adubo",
    author: ANA,
    record_of: { kind: "inspection", id: null },
    opened_task: null,
    attachments: [],
    created_at: "2026-10-17T11:32:00Z",
    ...overrides,
  };
}

export function someFigures(overrides: Partial<FiguresData> = {}): FiguresData {
  return {
    open: 5,
    overdue: 3,
    due_today: 1,
    created_in_month: 10,
    concluded_in_month: 8,
    on_time_percent: 83,
    ...overrides,
  };
}

export function aSummary(overrides: Partial<TaskSummaryData> = {}): TaskSummaryData {
  return {
    month: "2026-10",
    total: someFigures(),
    responsibles: [{ ...JOAO, figures: someFigures({ open: 3 }) }],
    areas: [{ id: AREA_ID, name: "Silos e Armazenagem", figures: someFigures() }],
    ...overrides,
  };
}
