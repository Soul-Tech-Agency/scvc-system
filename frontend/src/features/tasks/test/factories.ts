import type { Responsible } from "../api/people";
import type { Observation } from "../api/observations";
import type { RoutineRun } from "../api/routine-runs";
import type { Routine } from "../api/routines";
import type { Task, TaskSummary } from "../api/tasks";
import type { TaskFile } from "../api/files";
import type { TimelineEntry } from "../api/timeline";
import type { Sector } from "../api/wire";
import type { components } from "@/lib/api/schema";

type AreaData = components["schemas"]["AreaData"];
type PersonData = components["schemas"]["PersonData"];
type AttachmentData = components["schemas"]["AttachmentData"];
type ObservationData = components["schemas"]["ObservationData"];
type TaskStepData = components["schemas"]["TaskStepData"];
type FiguresData = components["schemas"]["FiguresData"];
type TaskSummaryData = TaskSummary;

export const ME_ID = "01960000-0000-7000-8000-000000000001";
export const JOAO_ID = "01960000-0000-7000-8000-000000000002";
export const PEDRO_ID = "01960000-0000-7000-8000-000000000003";
export const AREA_ID = "01960000-0000-7000-8000-00000000a001";
export const SECTOR_ID = "01960000-0000-7000-8000-00000000b001";
export const TASK_ID = "01960000-0000-7000-8000-00000000c001";
export const OBSERVATION_ID = "01960000-0000-7000-8000-00000000d001";
export const ROUTINE_ID = "01960000-0000-7000-8000-00000000e001";
export const RUN_ID = "01960000-0000-7000-8000-00000000e101";

export function aPerson(overrides: Partial<Responsible> = {}): Responsible & PersonData {
  const userId = overrides.user_id ?? JOAO_ID;
  return {
    kind: "member",
    id: userId ?? JOAO_ID,
    user_id: userId ?? JOAO_ID,
    name: "João Silva",
    member: true,
    access: true,
    status: "active",
    ...overrides,
  } as Responsible & PersonData;
}

export function aResponsible(overrides: Partial<Responsible> = {}): Responsible {
  return { kind: "member", id: JOAO_ID, user_id: JOAO_ID, name: "João Silva", member: true, access: true, status: "active", ...overrides };
}

export const LUIZ_ID = "01960000-0000-7000-8000-0000000000f1";
export const PEDRO_EMPLOYEE_ID = "01960000-0000-7000-8000-0000000000f2";
export const EMPLOYEE_JOAO = aResponsible();
export const EMPLOYEE_PEDRO = aResponsible({ kind: "member", id: PEDRO_ID, user_id: PEDRO_ID, name: "Pedro Lima" });
export const EMPLOYEE_LUIZ = aResponsible({ kind: "employee", id: LUIZ_ID, user_id: null, name: "Luiz Rocha", member: false, access: false });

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

export function aSector(overrides: Partial<Sector> = {}): Sector {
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

export function aTask(overrides: Partial<Task> = {}): Task {
  return {
    id: TASK_ID,
    number: 12,
    title: "Trocar lâmpada da moega",
    description: null,
    notes: null,
    area: { id: AREA_ID, name: "Silos e Armazenagem" },
    sector: null,
    requester: ANA,
    responsibles: [EMPLOYEE_JOAO, EMPLOYEE_PEDRO],
    caller_is_responsible: false,
    is_new: false,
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

export function aRoutine(overrides: Partial<Routine> = {}): Routine {
  return {
    id: ROUTINE_ID,
    title: "Tratar as galinhas",
    area: { id: AREA_ID, name: "Silos e Armazenagem" },
    sector: null,
    responsibles: [aResponsible({ name: "João" })],
    recurrence: { kind: "daily", every_days: null, weekdays: [] },
    start_date: "2026-10-01",
    items: [
      { id: "item-racao", text: "Ração" },
      { id: "item-agua", text: "Água" },
      { id: "item-ovos", text: "Ovos" },
    ],
    created_at: "2026-10-01T12:00:00Z",
    deleted_at: null,
    ...overrides,
  };
}

export function aRoutineRun(overrides: Partial<RoutineRun> = {}): RoutineRun {
  const { title, area, sector, responsibles, items } = aRoutine();
  return {
    id: RUN_ID,
    routine_id: ROUTINE_ID,
    day: "2026-10-17",
    title,
    area,
    sector,
    responsibles,
    items: items.map((item) => ({ item_id: item.id, text: item.text, checked: false })),
    status: "pending",
    not_done: false,
    late: false,
    concluded_by: null,
    concluded_at: null,
    caller_is_responsible: true,
    ...overrides,
  };
}

export function concludedRun(run: RoutineRun, checked: readonly string[], overrides: Partial<RoutineRun> = {}): RoutineRun {
  return {
    ...run,
    items: run.items.map((item) => ({ ...item, checked: checked.includes(item.item_id) })),
    status: "done",
    not_done: false,
    concluded_by: { user_id: ME_ID, name: "João", member: true },
    concluded_at: "2026-10-17T11:12:00Z",
    ...overrides,
  };
}

export function aStep(text: string, done = false): TaskStepData {
  return {
    id: `step-${text}`,
    text,
    position: 1,
    done,
    done_by: done ? JOAO : null,
    done_at: done ? "2026-10-17T11:32:00Z" : null,
    created_at: "2026-10-17T11:00:00Z",
  };
}

export function aFile(overrides: Partial<TaskFile> = {}): TaskFile {
  return {
    id: "f1",
    kind: "pdf",
    name: "orcamento.pdf",
    content_type: "application/pdf",
    size_bytes: 1_258_291,
    uploaded_by: JOAO,
    uploaded_at: "2026-10-17T11:32:00Z",
    removable: true,
    ...overrides,
  };
}

export function anEntry(overrides: Partial<TimelineEntry> = {}): TimelineEntry {
  return {
    kind: "created",
    id: TASK_ID,
    at: "2026-10-17T11:00:00Z",
    author: null,
    integration: false,
    comment: null,
    observation: null,
    status: null,
    file: null,
    concluded_on: null,
    ...overrides,
  };
}

export function aComment(id: string, text: string, overrides: Partial<TimelineEntry> = {}, editable = false): TimelineEntry {
  return anEntry({ kind: "comment", id, author: aResponsible(), comment: { text, edited_at: null, editable }, ...overrides });
}

export function theComment({ id, at, author, comment }: TimelineEntry) {
  return { id, at, author, text: "", edited_at: null, editable: false, ...comment };
}

export function anAttachment(overrides: Partial<AttachmentData> = {}): AttachmentData {
  return {
    id: "attachment-1",
    kind: "photo",
    content_type: "image/jpeg",
    size_bytes: 1_887_437,
    uploaded_by: ANA,
    uploaded_at: "2026-10-17T11:33:00Z",
    removed_by: null,
    removed_at: null,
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
    responsibles: [{ ...EMPLOYEE_JOAO, figures: someFigures({ open: 3 }) }],
    areas: [{ id: AREA_ID, name: "Silos e Armazenagem", figures: someFigures() }],
    ...overrides,
  };
}

export function asObservation(value: ObservationData): Observation {
  return value as unknown as Observation;
}

type OpenedTaskData = components["schemas"]["OpenedTaskData"];

export function anOpenedTask(overrides: Partial<OpenedTaskData> & { caller_is_responsible?: boolean } = {}) {
  return {
    id: TASK_ID,
    number: 13,
    title: "Fixar a escada",
    status: "to_do",
    situation: null,
    deadline: null,
    responsibles: [],
    caller_is_responsible: false,
    ...overrides,
  } as OpenedTaskData & { caller_is_responsible: boolean };
}
