import type { operations } from "@/lib/api/schema";

export type AreaListParams = NonNullable<operations["tasks_area_list"]["parameters"]["query"]>;
export type SectorListParams = NonNullable<operations["tasks_sector_list"]["parameters"]["query"]>;
type SchemaTaskListParams = NonNullable<operations["tasks_task_list"]["parameters"]["query"]>;
export type TaskListParams = SchemaTaskListParams & { responsible_kind?: "employee" };
export type MyTaskListParams = NonNullable<operations["tasks_task_list_mine"]["parameters"]["query"]>;
export type TaskSummaryParams = NonNullable<operations["tasks_task_summary"]["parameters"]["query"]>;
export type ObservationListParams = NonNullable<operations["tasks_observation_list"]["parameters"]["query"]>;
export type RoutineListParams = NonNullable<operations["tasks_routine_list"]["parameters"]["query"]>;
export type RoutineRunListParams = NonNullable<operations["tasks_routine_run_list"]["parameters"]["query"]>;

const ROOT = ["tasks"] as const;

export const tasksKeys = {
  all: ROOT,
};

export const areaKeys = {
  all: [...ROOT, "areas"] as const,
  lists: () => [...areaKeys.all, "list"] as const,
  list: (params: AreaListParams) => [...areaKeys.lists(), params] as const,
};

export const sectorKeys = {
  all: [...ROOT, "sectors"] as const,
  lists: () => [...sectorKeys.all, "list"] as const,
  list: (params: SectorListParams) => [...sectorKeys.lists(), params] as const,
  every: () => [...sectorKeys.lists(), "every"] as const,
  details: () => [...sectorKeys.all, "detail"] as const,
  detail: (id: string) => [...sectorKeys.details(), id] as const,
};

export const taskKeys = {
  all: [...ROOT, "tasks"] as const,
  lists: () => [...taskKeys.all, "list"] as const,
  list: (params: TaskListParams) => [...taskKeys.lists(), params] as const,
  mines: () => [...taskKeys.all, "mine"] as const,
  mine: (params: MyTaskListParams) => [...taskKeys.mines(), params] as const,
  summaries: () => [...taskKeys.all, "summary"] as const,
  summary: (params: TaskSummaryParams) => [...taskKeys.summaries(), params] as const,
  details: () => [...taskKeys.all, "detail"] as const,
  detail: (id: string) => [...taskKeys.details(), id] as const,
  timeline: (id: string) => [...taskKeys.all, "timeline", id] as const,
  steps: (id: string) => [...taskKeys.all, "steps", id] as const,
  files: (id: string) => [...taskKeys.all, "files", id] as const,
  filePreview: (id: string, fileId: string) => [...taskKeys.all, "file-preview", id, fileId] as const,
};

export const routineKeys = {
  all: [...ROOT, "routines"] as const,
  lists: () => [...routineKeys.all, "list"] as const,
  list: (params: RoutineListParams) => [...routineKeys.lists(), params] as const,
  details: () => [...routineKeys.all, "detail"] as const,
  detail: (id: string) => [...routineKeys.details(), id] as const,
};

export const routineRunKeys = {
  all: [...ROOT, "routine-runs"] as const,
  lists: () => [...routineRunKeys.all, "list"] as const,
  list: (params: RoutineRunListParams) => [...routineRunKeys.lists(), params] as const,
  mine: () => [...routineRunKeys.all, "mine"] as const,
  details: () => [...routineRunKeys.all, "detail"] as const,
  detail: (id: string) => [...routineRunKeys.details(), id] as const,
};

export const observationKeys = {
  all: [...ROOT, "observations"] as const,
  lists: () => [...observationKeys.all, "list"] as const,
  list: (params: ObservationListParams) => [...observationKeys.lists(), params] as const,
  details: () => [...observationKeys.all, "detail"] as const,
  detail: (id: string) => [...observationKeys.details(), id] as const,
};

export const dailyReportKeys = {
  all: [...ROOT, "daily-report"] as const,
  detail: (date: string) => [...dailyReportKeys.all, date] as const,
};

export const attachmentPreviewKey = (observationId: string, id: string) =>
  ["tasks-attachment-preview", observationId, id] as const;
