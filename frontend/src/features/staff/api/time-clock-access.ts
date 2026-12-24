import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useState } from "react";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { employeeQueryOptions, type Employee } from "./employees";
import { employeeKeys, memberKeys, staffKeys } from "./keys";
import { withinWriteTimeout } from "./time-clock";

export type TimeClockAccess = components["schemas"]["TimeClockAccessData"];
export type ShownAccount = components["schemas"]["AccountNameData"];

export const LINKED_ELSEWHERE: TimeClockAccess = { state: "not_a_member" };

const MEMBER_CHECK_MS = 2_000;
const MEMBER_CHECKS = 10;

function readEmployeeNow(queryClient: QueryClient, id: string): Promise<Employee> {
  return queryClient.fetchQuery({ ...employeeQueryOptions(id), staleTime: 0, retry: false, networkMode: "always" });
}

export function useReadEmployeeNow(id: string): () => Promise<Employee> {
  const queryClient = useQueryClient();
  return useCallback(() => readEmployeeNow(queryClient, id), [queryClient, id]);
}

export function useTimeClockAccess(id: string, { enabled }: { enabled: boolean }) {
  return useQuery({
    queryKey: employeeKeys.timeClock(id),
    queryFn: async ({ signal }) =>
      dataOf(await api.GET("/employees/{id}/time-clock", { params: { path: { id } }, signal })).data,
    enabled,
    staleTime: 0,
  });
}

export function useInviteToTimeClock(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (phone: string) =>
      withinWriteTimeout(
        async (signal) =>
          dataOf(
            await api.POST("/employees/{id}/time-clock/invitation", { params: { path: { id } }, body: { phone }, signal }),
          ).data,
      ),
    onSuccess: (access) => {
      queryClient.setQueryData(employeeKeys.timeClock(id), access);
      void queryClient.invalidateQueries({ queryKey: employeeKeys.timeClock(id) });
    },
  });
}

export function useShowAccountName(id: string) {
  return useMutation({
    mutationFn: async () =>
      dataOf(await api.POST("/employees/{id}/time-clock/account-name", { params: { path: { id } } })).data,
    gcTime: 0,
  });
}

export function useReleaseTimeClock(
  id: string,
  { onReleased, onUnconfirmed }: { onReleased: (access: TimeClockAccess) => void; onUnconfirmed: () => void },
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (reference: string) => {
      try {
        return dataOf(await api.POST("/employees/{id}/time-clock/release", { params: { path: { id } }, body: { reference } })).data;
      } catch (error) {
        onUnconfirmed();
        const employee = await readEmployeeNow(queryClient, id).catch(() => null);
        if (employee?.user_id) return LINKED_ELSEWHERE;
        throw error;
      }
    },
    onSuccess: (access) => {
      onReleased(access);
      return queryClient.invalidateQueries({ queryKey: staffKeys.all });
    },
  });
}

export function useReadAfterRelease(employee: Employee): {
  released: TimeClockAccess | null;
  onReleased: (access: TimeClockAccess) => void;
} {
  const queryClient = useQueryClient();
  const [access, setAccess] = useState<TimeClockAccess | null>(null);
  const [checksLeft, setChecksLeft] = useState(0);
  const released = checksLeft > 0 && employee.user_is_member === false ? access : null;
  const waiting = released !== null;
  useEffect(() => {
    if (!waiting) return;
    const timer = window.setTimeout(() => {
      setChecksLeft((left) => left - 1);
      void queryClient.invalidateQueries({ queryKey: employeeKeys.detail(employee.id) });
      void queryClient.invalidateQueries({ queryKey: memberKeys.all });
    }, MEMBER_CHECK_MS);
    return () => window.clearTimeout(timer);
  }, [queryClient, employee.id, waiting, checksLeft]);
  const onReleased = useCallback((answer: TimeClockAccess) => {
    setAccess(answer);
    setChecksLeft(MEMBER_CHECKS);
  }, []);
  return { released, onReleased };
}
