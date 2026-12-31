import { useMutation, useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { useCallback, useEffect, useRef, useState } from "react";

import { isApiError } from "@/lib/api/api-error";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { notify } from "@/lib/notify";

import { isSamePhone } from "../lib/invitation";
import { employeeQueryOptions, type Employee } from "./employees";
import { employeeKeys, memberKeys, staffKeys } from "./keys";
import { withinReadTimeout, withinWriteTimeout } from "./time-clock";

export type TimeClockAccess = components["schemas"]["TimeClockAccessData"];
export type ShownAccount = components["schemas"]["AccountNameData"];
type Refusal = { phone: string; message: string };
type Release = { access: TimeClockAccess; refusal: Refusal | null };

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
    },
    onSettled: () => {
      void queryClient.invalidateQueries({ queryKey: employeeKeys.timeClock(id) });
    },
  });
}

export function useShowAccountName(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async () =>
      dataOf(await api.POST("/employees/{id}/time-clock/account-name", { params: { path: { id } } })).data,
    onSuccess: () => queryClient.refetchQueries({ queryKey: employeeKeys.timeClock(id) }, { throwOnError: true }),
    gcTime: 0,
  });
}

export function useReleaseTimeClock(
  id: string,
  { onReleased, onUnconfirmed }: { onReleased: (access: TimeClockAccess, refusal: Refusal | null) => void; onUnconfirmed: () => void },
) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async ({ reference, phone }: ShownAccount): Promise<Release> => {
      try {
        const access = await withinWriteTimeout(
          async (signal) =>
            dataOf(
              await api.POST("/employees/{id}/time-clock/release", { params: { path: { id } }, body: { reference }, signal }),
            ).data,
        );
        return { access, refusal: null };
      } catch (error) {
        onUnconfirmed();
        const employee = await withinReadTimeout(readEmployeeNow(queryClient, id));
        if (!employee?.user_id) throw error;
        const refused = isApiError(error) && error.status === 409;
        return { access: LINKED_ELSEWHERE, refusal: refused ? { phone, message: error.message } : null };
      }
    },
    onSuccess: ({ access, refusal }) => {
      onReleased(access, refusal);
      return queryClient.invalidateQueries({ queryKey: staffKeys.all });
    },
  });
}

export function useReadAfterRelease(employee: Employee): {
  released: TimeClockAccess | null;
  onReleased: (access: TimeClockAccess, refusal?: Refusal | null) => void;
} {
  const queryClient = useQueryClient();
  const [access, setAccess] = useState<TimeClockAccess | null>(null);
  const [refusal, setRefusal] = useState<Refusal | null>(null);
  const compared = useRef<Refusal | null>(null);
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
  useEffect(() => {
    if (!refusal || compared.current === refusal || !employee.user_phone) return;
    compared.current = refusal;
    if (!isSamePhone(employee.user_phone, refusal.phone)) notify.error(refusal.message);
  }, [refusal, employee.user_phone]);
  const onReleased = useCallback((answer: TimeClockAccess, refused: Refusal | null = null) => {
    setAccess(answer);
    setRefusal(refused);
    setChecksLeft(MEMBER_CHECKS);
  }, []);
  return { released, onReleased };
}
