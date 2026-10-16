import type { ChangeRecordListParams, RequestRecordListParams } from "./types";

export const changeRecordKeys = {
  all: ["change-records"] as const,
  lists: () => [...changeRecordKeys.all, "list"] as const,
  list: (params: ChangeRecordListParams) => [...changeRecordKeys.lists(), params] as const,
  details: () => [...changeRecordKeys.all, "detail"] as const,
  detail: (id: string) => [...changeRecordKeys.details(), id] as const,
};

export const requestRecordKeys = {
  all: ["request-records"] as const,
  lists: () => [...requestRecordKeys.all, "list"] as const,
  list: (params: RequestRecordListParams) => [...requestRecordKeys.lists(), params] as const,
  details: () => [...requestRecordKeys.all, "detail"] as const,
  detail: (id: string) => [...requestRecordKeys.details(), id] as const,
};

export const auditActorKeys = {
  all: ["audit-actors"] as const,
  members: () => [...auditActorKeys.all, "members"] as const,
};
