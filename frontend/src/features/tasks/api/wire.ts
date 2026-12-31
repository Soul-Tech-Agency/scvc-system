import { z } from "zod";

import type { components } from "@/lib/api/schema";

import { responsibleSchema, summaryRowSchema, type Responsible } from "./people";


type TaskData = components["schemas"]["TaskData"];
type TaskListBody = components["schemas"]["TaskListBody"];
type SummaryData = components["schemas"]["TaskSummaryData"];
type ObservationData = components["schemas"]["ObservationData"];
type ObservationListBody = components["schemas"]["ObservationListBody"];
type SectorData = components["schemas"]["SectorData"];
type SectorListBody = components["schemas"]["SectorListBody"];
type RoutineData = components["schemas"]["RoutineData"];
type RoutineListBody = components["schemas"]["RoutineListBody"];
type RoutineRunData = components["schemas"]["RoutineRunData"];
type RoutineRunListBody = components["schemas"]["RoutineRunListBody"];
type OpenedTaskData = components["schemas"]["OpenedTaskData"];
type DailyReportData = components["schemas"]["DailyReportData"];

const taskExtras = z.object({
  responsibles: z.array(responsibleSchema),
  caller_is_responsible: z.boolean(),
});

const openedTaskExtras = taskExtras;

export type Task = Omit<TaskData, "responsibles"> & { responsibles: Responsible[]; caller_is_responsible: boolean };
export type TaskPage = Omit<TaskListBody, "data"> & { data: Task[] };
export type OpenedTask = Omit<OpenedTaskData, "responsibles"> & { responsibles: Responsible[]; caller_is_responsible: boolean };
export type Observation = Omit<ObservationData, "opened_task"> & { opened_task: OpenedTask | null };
export type ObservationPage = Omit<ObservationListBody, "data"> & { data: Observation[] };
export type SummaryRow = z.infer<typeof summaryRowSchema> & { figures: SummaryData["responsibles"][number]["figures"] };
export type TaskSummary = Omit<SummaryData, "responsibles"> & { responsibles: SummaryRow[] };

export type Sector = Omit<SectorData, "caretakers"> & { caretakers: Responsible[] };
export type SectorPage = Omit<SectorListBody, "data"> & { data: Sector[] };

const sectorExtras = z.object({ caretakers: z.array(responsibleSchema) });

export function toSector(raw: SectorData): Sector {
  return { ...raw, ...sectorExtras.parse(raw) };
}

export function toSectorPage(raw: SectorListBody): SectorPage {
  return { ...raw, data: raw.data.map(toSector) };
}

export type Routine = Omit<RoutineData, "responsibles"> & { responsibles: Responsible[] };
export type RoutinePage = Omit<RoutineListBody, "data"> & { data: Routine[] };

const routineExtras = z.object({ responsibles: z.array(responsibleSchema) });

export function toRoutine(raw: RoutineData): Routine {
  return { ...raw, ...routineExtras.parse(raw) };
}

export function toRoutinePage(raw: RoutineListBody): RoutinePage {
  return { ...raw, data: raw.data.map(toRoutine) };
}

export type RoutineRun = Omit<RoutineRunData, "responsibles"> & { responsibles: Responsible[] };
export type RoutineRunPage = Omit<RoutineRunListBody, "data"> & { data: RoutineRun[] };

export function toRoutineRun(raw: RoutineRunData): RoutineRun {
  return { ...raw, ...routineExtras.parse(raw) };
}

export function toRoutineRunPage(raw: RoutineRunListBody): RoutineRunPage {
  return { ...raw, data: raw.data.map(toRoutineRun) };
}

export type DailyReport = Omit<DailyReportData, "routines"> & {
  routines: (Omit<DailyReportData["routines"][number], "responsibles"> & { responsibles: Responsible[] })[];
};

export function toDailyReport(raw: DailyReportData): DailyReport {
  return { ...raw, routines: raw.routines.map((run) => ({ ...run, ...routineExtras.parse(run) })) };
}

export function toTask(raw: TaskData): Task {
  return { ...raw, ...taskExtras.parse(raw) };
}

export function toTaskPage(raw: TaskListBody): TaskPage {
  return { ...raw, data: raw.data.map(toTask) };
}

export function toTaskSummary(raw: SummaryData): TaskSummary {
  return {
    ...raw,
    responsibles: raw.responsibles.map((row) => ({ ...summaryRowSchema.parse(row), figures: row.figures })),
  };
}

export function toObservation(raw: ObservationData): Observation {
  const opened = raw.opened_task;
  return { ...raw, opened_task: opened === null ? null : { ...opened, ...openedTaskExtras.parse(opened) } };
}

export function toObservationPage(raw: ObservationListBody): ObservationPage {
  return { ...raw, data: raw.data.map(toObservation) };
}
