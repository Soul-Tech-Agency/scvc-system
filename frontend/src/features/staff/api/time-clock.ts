import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { TIMEOUT_CODE, TIMEOUT_MESSAGE, ApiError } from "@/lib/api/api-error";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { mayHaveBeenSaved, refuseUnexpectedRepeat, useRegisterKey, useRegisterKeys } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";

import { isNotFound } from "../lib/page-errors";
import { addDays, type PunchRole } from "../lib/time";
import { staffKeys, timeKeys } from "./keys";

export type TimeSheet = components["schemas"]["TimeSheetData"];
export type TimeSheetBody = components["schemas"]["TimeSheetBody"];
export type OwnTimeSheetBody = components["schemas"]["OwnTimeSheetBody"];
export type SheetDay = components["schemas"]["SheetDayData"];
export type Pair = components["schemas"]["PairData"];
export type DisregardedPunch = components["schemas"]["DisregardedPunchData"];
export type TimeSheetDayBody = components["schemas"]["TimeSheetDayBody"];
export type DayEmployee = components["schemas"]["DayEmployeeData"];
export type DayToCheck = components["schemas"]["DayToCheckData"];
export type Closing = components["schemas"]["ClosingData"];
export type CloseBody = components["schemas"]["CloseTimeSheetBody"];
export type TimePunch = components["schemas"]["TimePunchData"];
export type TimePunchList = components["schemas"]["TimePunchListBody"];
export type Adjustment = components["schemas"]["AdjustmentData"];
export type RegisteredPunch = components["schemas"]["RegisteredPunchData"];
export type WorkSchedule = components["schemas"]["WorkScheduleData"];
export type Absence = components["schemas"]["AbsenceData"];
export type AbsenceKind = components["schemas"]["AbsenceKindData"];
export type DaySituation = components["schemas"]["DaySituationData"];
export type SituationDays = components["schemas"]["SituationDaysData"];

function useCompanyId(): string {
  return useActiveCompany()?.company.id ?? "";
}

export function useTimeSheet(employeeId: string, month: string, { enabled = true } = {}) {
  return useQuery({
    queryKey: timeKeys.sheet(employeeId, month),
    queryFn: async ({ signal }) =>
      dataOf(
        await api.GET("/employees/{id}/time-sheets/{month}", { params: { path: { id: employeeId, month } }, signal }),
      ),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function ownTimeSheetOptions(companyId: string, month: string) {
  return queryOptions({
    queryKey: timeKeys.ownSheet(companyId, month),
    queryFn: async ({ signal }) =>
      dataOf(
        await api.GET("/employees/me/time-sheets/{month}", {
          params: { path: { month } },
          headers: companyHeaders(companyId),
          signal,
        }),
      ),
    retry: false,
    networkMode: "always",
  });
}

export function useOwnTimeSheet(month: string, { enabled = true } = {}) {
  const companyId = useCompanyId();
  const ofTheCompany = timeKeys.ownSheets(companyId);
  return useQuery({
    ...ownTimeSheetOptions(companyId, month),
    placeholderData: (previous, query) =>
      ofTheCompany.every((part, index) => query?.queryKey[index] === part) ? previous : undefined,
    enabled,
  });
}

export function useTimeSheetDay(date: string) {
  return useQuery({
    queryKey: timeKeys.day(date),
    queryFn: async ({ signal }) => dataOf(await api.GET("/time-sheets/day", { params: { query: { date } }, signal })),
    placeholderData: keepPreviousData,
  });
}

export function useDayPunches(employeeId: string, date: string, { enabled = true } = {}) {
  return useQuery({
    queryKey: timeKeys.punches(employeeId, date),
    queryFn: async ({ signal }) =>
      dataOf(
        await api.GET("/time-punches", {
          params: { query: { employee_id: employeeId, from: date, to: addDays(date, 1), per_page: 100 } },
          signal,
        }),
      ),
    enabled,
  });
}

export function useOwnDayPunches(date: string, { enabled = true } = {}) {
  return useQuery({
    queryKey: timeKeys.ownPunches(useCompanyId(), date),
    queryFn: async ({ signal }) =>
      dataOf(
        await api.GET("/employees/me/time-punches", { params: { query: { from: date, to: addDays(date, 1), per_page: 100 } }, signal }),
      ),
    enabled,
  });
}

function useTimeMutation<TVariables, TResult>(mutationFn: (variables: TVariables) => Promise<TResult>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: staffKeys.all }),
  });
}

const WRITE_TIMEOUT = 15_000;
const READ_TIMEOUT = 10_000;

export function withinReadTimeout<T>(reading: Promise<T>): Promise<T | null> {
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve(null), READ_TIMEOUT);
    void reading
      .catch(() => null)
      .then((result) => {
        clearTimeout(timer);
        resolve(result);
      });
  });
}

export async function withinWriteTimeout<T>(write: (signal: AbortSignal) => Promise<T>): Promise<T> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), WRITE_TIMEOUT);
  try {
    return await write(controller.signal);
  } catch (error) {
    if (controller.signal.aborted) throw new ApiError({ status: 503, code: TIMEOUT_CODE, message: TIMEOUT_MESSAGE });
    throw error;
  } finally {
    clearTimeout(timer);
  }
}

const REGISTER_PUNCH_PATH = "/time-punches";

type PunchOfTheTap = { companyId: string; lastPunchId: string | null | undefined; role?: PunchRole; sameTap: boolean };

async function registerPunch({ companyId, lastPunchId, role }: PunchOfTheTap, key: string): Promise<RegisteredPunch> {
  const fields = { ...(lastPunchId === undefined ? {} : { last_punch_id: lastPunchId }), ...(role ? { role } : {}) };
  const body = Object.keys(fields).length > 0 ? fields : undefined;
  return withinWriteTimeout(
    async (signal) =>
      dataOf(
        await api.POST(REGISTER_PUNCH_PATH, {
          body,
          params: { header: { "Idempotency-Key": key } },
          headers: companyHeaders(companyId),
          signal,
        }),
      ).data,
  );
}

export function useRegisterPunch() {
  const queryClient = useQueryClient();
  const keyOf = useRegisterKeys(REGISTER_PUNCH_PATH);
  return useMutation({
    mutationFn: (tap: PunchOfTheTap) => {
      const { send, renew } = keyOf(undefined, tap.companyId);
      if (!tap.sameTap) renew();
      return send((key) => registerPunch(tap, key));
    },
    onSuccess: (saved, { companyId }) => {
      queryClient.setQueriesData<OwnTimeSheetBody>({ queryKey: timeKeys.ownSheets(companyId) }, (sheet) =>
        sheet ? { ...sheet, meta: { ...sheet.meta, last_punch_id: saved.id } } : sheet,
      );
      void queryClient.invalidateQueries({ queryKey: staffKeys.all, refetchType: "none" });
    },
  });
}

export function addPunchPath(employeeId: string): string {
  return `/employees/${employeeId}/time-punches`;
}

export function useAddPunch(employeeId: string) {
  const queryClient = useQueryClient();
  const { companyId, send } = useRegisterKey(addPunchPath(employeeId));
  const refresh = () => queryClient.invalidateQueries({ queryKey: staffKeys.all });
  return useMutation({
    mutationFn: ({ answerLost, ...body }: { punched_at: string; reason: string; answerLost: boolean }) =>
      send(async (key) => {
        const result = await api.POST("/employees/{id}/time-punches", {
          params: { path: { id: employeeId }, header: { "Idempotency-Key": key } },
          body,
          headers: companyHeaders(companyId),
        });
        return refuseUnexpectedRepeat({ punch: dataOf(result).data, alreadySaved: result.response.status === 200 }, answerLost);
      }),
    onSuccess: refresh,
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void refresh();
    },
  });
}

export function useChangePunch() {
  return useTimeMutation(
    async ({ id, ...body }: { id: string; punched_at: string; reason: string; version: number }) =>
      dataOf(await api.PATCH("/time-punches/{id}", { params: { path: { id } }, body })).data,
  );
}

export function useDisregardPunch() {
  return useTimeMutation(
    async ({ id, reason }: { id: string; reason: string }) =>
      dataOf(await api.POST("/time-punches/{id}/disregard", { params: { path: { id } }, body: { reason } })).data,
  );
}

export function useCheckRole() {
  return useTimeMutation(
    async ({ id, ...body }: { id: string; accept: boolean; reason?: string; version: number }) =>
      dataOf(await api.POST("/time-punches/{id}/check-role", { params: { path: { id } }, body })).data,
  );
}

export function useCloseTimeSheet(employeeId: string, month: string) {
  return useTimeMutation(
    async (body: CloseBody) =>
      dataOf(
        await api.POST("/employees/{id}/time-sheets/{month}/close", {
          params: { path: { id: employeeId, month } },
          body,
        }),
      ).data,
  );
}

export function useReopenTimeSheet(employeeId: string, month: string) {
  return useTimeMutation(
    async (reason: string) =>
      dataOf(
        await api.POST("/employees/{id}/time-sheets/{month}/reopen", {
          params: { path: { id: employeeId, month } },
          body: { reason },
        }),
      ).data,
  );
}

export function useWorkSchedules(employeeId: string) {
  return useQuery({
    queryKey: timeKeys.schedules(employeeId),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/employees/{id}/work-schedules", { params: { path: { id: employeeId } }, signal })).data,
    staleTime: "static",
    gcTime: 0,
  });
}

function useExpectedHoursMutation<TVariables, TResult>(mutationFn: (variables: TVariables) => Promise<TResult>) {
  const queryClient = useQueryClient();
  const refresh = () => queryClient.invalidateQueries({ queryKey: staffKeys.all });
  return useMutation({
    mutationFn,
    onSuccess: refresh,
    onError: () => void refresh(),
  });
}

export function useSetWorkSchedule(employeeId: string) {
  return useExpectedHoursMutation(
    async ({ startsOn, minutes, updatedAt }: { startsOn: string; minutes: number[]; updatedAt: string | null }) =>
      dataOf(
        await api.PUT("/employees/{id}/work-schedules/{starts_on}", {
          params: { path: { id: employeeId, starts_on: startsOn } },
          body: { minutes, updated_at: updatedAt },
        }),
      ).data,
  );
}

export function useRemoveWorkSchedule(employeeId: string) {
  const queryClient = useQueryClient();
  return useExpectedHoursMutation(async ({ starts_on, updated_at }: WorkSchedule) => {
    let wasThere = true;
    try {
      await api.DELETE("/employees/{id}/work-schedules/{starts_on}", {
        params: { path: { id: employeeId, starts_on }, query: { updated_at } },
      });
    } catch (error) {
      if (!isNotFound(error)) throw error;
      wasThere = false;
    }
    queryClient.setQueryData<WorkSchedule[]>(timeKeys.schedules(employeeId), (schedules) =>
      schedules?.filter((schedule) => schedule.starts_on !== starts_on),
    );
    return wasThere;
  });
}

export function useRegisterAbsence(employeeId: string) {
  return useExpectedHoursMutation(
    async (body: { kind: AbsenceKind; starts_on: string; ends_on: string }) =>
      dataOf(await api.POST("/employees/{id}/absences", { params: { path: { id: employeeId } }, body })).data,
  );
}

export function useRemoveAbsence() {
  return useExpectedHoursMutation(async (id: string) => {
    await api.DELETE("/absences/{id}", { params: { path: { id } } });
  });
}
