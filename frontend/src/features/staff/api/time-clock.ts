import { keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { TIMEOUT_CODE, TIMEOUT_MESSAGE, ApiError } from "@/lib/api/api-error";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { addDays } from "../lib/time";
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
export type TimePunch = components["schemas"]["TimePunchData"];
export type TimePunchList = components["schemas"]["TimePunchListBody"];
export type Adjustment = components["schemas"]["AdjustmentData"];
export type RegisteredPunch = components["schemas"]["RegisteredPunchData"];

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

type PunchOfTheTap = { companyId: string; lastPunchId: string | null | undefined };

async function registerPunch({ companyId, lastPunchId }: PunchOfTheTap): Promise<RegisteredPunch> {
  const body = lastPunchId === undefined ? undefined : { last_punch_id: lastPunchId };
  return withinWriteTimeout(
    async (signal) => dataOf(await api.POST("/time-punches", { body, headers: companyHeaders(companyId), signal })).data,
  );
}

export function useRegisterPunch() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: registerPunch,
    onSuccess: (saved, { companyId }) => {
      queryClient.setQueriesData<OwnTimeSheetBody>({ queryKey: timeKeys.ownSheets(companyId) }, (sheet) =>
        sheet ? { ...sheet, meta: { ...sheet.meta, last_punch_id: saved.id } } : sheet,
      );
      void queryClient.invalidateQueries({ queryKey: staffKeys.all, refetchType: "none" });
    },
  });
}

export function useAddPunch(employeeId: string) {
  return useTimeMutation(
    async (body: { punched_at: string; reason: string }) =>
      dataOf(await api.POST("/employees/{id}/time-punches", { params: { path: { id: employeeId } }, body })).data,
  );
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

export function useCloseTimeSheet(employeeId: string, month: string) {
  return useTimeMutation(
    async (signedOn: string) =>
      dataOf(
        await api.POST("/employees/{id}/time-sheets/{month}/close", {
          params: { path: { id: employeeId, month } },
          body: { signed_on: signedOn },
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
