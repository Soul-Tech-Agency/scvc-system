import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";
import { useState } from "react";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { ownEmployeeKeys } from "@/lib/account/employee-link";
import { ACCESS_CHECK_INTERVAL } from "@/lib/account/queries";
import { api, companyHeaders, dataOf } from "@/lib/api/client";
import { isApiError } from "@/lib/api/api-error";
import { mayHaveBeenSaved, useRegisterKey } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { partnerKeys, partnerQueryOptions, type Partner, type PartnerType } from "@/lib/records/partners";

import { isNotFound } from "../lib/page-errors";
import { salaryChangeOf } from "./salary-change";
import { employeeKeys, memberKeys, staffKeys, type EmployeeListParams } from "./keys";

export type Employee = components["schemas"]["EmployeeData"];
export type EmployeePage = components["schemas"]["EmployeeListBody"];
export type EmploymentKind = components["schemas"]["EmploymentKindData"];
export type RegisterEmployeeBody = components["schemas"]["RegisterEmployeeBody"];
export type UpdateEmployeeBody = components["schemas"]["UpdateEmployeeBody"];
export type EmployeeWithLaunches = Employee;
export type Member = components["schemas"]["MemberDetailsData"];

export const REGISTER_PARTNER_PATH = "/partners";
export const EMPLOYEE_PARTNER_FORM = "employee";
export const NOT_ADMITTED_YET = "not_admitted_yet";
export const EMPLOYEES_PAGE_SIZE = 100;

export async function fetchEmployees(params: EmployeeListParams, signal?: AbortSignal, companyId?: string): Promise<EmployeePage> {
  return dataOf(await api.GET("/employees", { params: { query: params }, signal, headers: companyHeaders(companyId) }));
}

export async function fetchEmployee(id: string, signal?: AbortSignal): Promise<Employee> {
  return dataOf(await api.GET("/employees/{id}", { params: { path: { id } }, signal })).data;
}

export async function fetchOwnEmployee(companyId: string, signal?: AbortSignal): Promise<Employee> {
  return dataOf(await api.GET("/employees/me", { signal, headers: companyHeaders(companyId) })).data;
}

export function employeeQueryOptions(id: string) {
  return queryOptions({
    queryKey: employeeKeys.detail(id),
    queryFn: ({ signal }) => fetchEmployee(id, signal),
  });
}

export function useEmployees(params: EmployeeListParams, { enabled = true, companyId }: { enabled?: boolean; companyId?: string } = {}) {
  return useQuery({
    queryKey: employeeKeys.list(params),
    queryFn: ({ signal }) => fetchEmployees(params, signal, companyId),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useEmployee(id: string) {
  return useQuery(employeeQueryOptions(id));
}

function isWaitingForAccess(error: unknown): boolean {
  return isNotFound(error) || (isApiError(error) && error.code === NOT_ADMITTED_YET);
}

export function useOwnEmployee({ untilLinked = false } = {}) {
  const companyId = useActiveCompany()?.company.id ?? "";
  const queryClient = useQueryClient();
  const [waiting, setWaiting] = useState<{ companyId: string; error: Error } | null>(null);
  const query = useQuery({
    queryKey: employeeKeys.own(companyId),
    queryFn: async ({ signal }) => {
      const employee = await fetchOwnEmployee(companyId, signal);
      const link = ownEmployeeKeys.detail(companyId);
      if (queryClient.getQueryState(link)?.status === "error") void queryClient.invalidateQueries({ queryKey: link });
      return employee;
    },
    retry: false,
    refetchInterval: ({ state }) => (untilLinked && state.data === undefined ? ACCESS_CHECK_INTERVAL : false),
  });
  const { data, isPending, refetch } = query;
  const answered = data !== undefined || isWaitingForAccess(query.error);
  if (answered && (waiting?.error ?? null) !== query.error) setWaiting(query.error ? { companyId, error: query.error } : null);
  const error = !answered && waiting?.companyId === companyId ? waiting.error : query.error;
  return { data, error, isPending: isPending && !error, refetch };
}

function useStaffMutation<TVariables, TResult>(mutationFn: (variables: TVariables) => Promise<TResult>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: staffKeys.all }),
  });
}

export function useRegisterEmployee() {
  const companyId = useActiveCompany()?.company.id;
  return useStaffMutation(
    async (body: RegisterEmployeeBody) =>
      dataOf(await api.POST("/employees", { body, headers: companyHeaders(companyId) })).data,
  );
}

export function useUpdateEmployee(id: string, companyId?: string) {
  return useStaffMutation(async (body: UpdateEmployeeBody) => {
    const answer = dataOf(
      await api.PATCH("/employees/{id}", { params: { path: { id } }, body, headers: companyHeaders(companyId) }),
    );
    return { employee: answer.data, change: salaryChangeOf(answer.data) };
  });
}

export function useEditSalaryLaunchAmount(id: string, companyId?: string) {
  return useStaffMutation(
    async ({ launchId, amount, reason }: { launchId: string; amount: number; reason: string }) =>
      dataOf(
        await api.PUT("/employees/{id}/salary-launches/{launch_id}/amount", {
          params: { path: { id, launch_id: launchId } },
          body: { amount, reason },
          headers: companyHeaders(companyId),
        }),
      ).data,
  );
}

export function useStopSalaryLaunches(id: string, companyId?: string) {
  return useStaffMutation(async (body: components["schemas"]["StopSalaryLaunchesBody"]) =>
    dataOf(
      await api.POST("/employees/{id}/salary-launches/stop", {
        params: { path: { id } },
        body,
        headers: companyHeaders(companyId),
      }),
    ).data,
  );
}

export function useResumeSalaryLaunches(id: string, companyId?: string) {
  return useStaffMutation(async (month: string) =>
    dataOf(
      await api.POST("/employees/{id}/salary-launches/resume", {
        params: { path: { id } },
        body: { month },
        headers: companyHeaders(companyId),
      }),
    ).data,
  );
}

export function useTerminateEmployee(id: string) {
  return useStaffMutation(
    async (terminatedOn: string) =>
      dataOf(
        await api.POST("/employees/{id}/terminate", {
          params: { path: { id } },
          body: { terminated_on: terminatedOn },
        }),
      ).data,
  );
}

export function useChangeEmployeeKind(id: string, companyId?: string) {
  return useStaffMutation(
    async (body: components["schemas"]["ChangeEmployeeKindBody"]) =>
      dataOf(
        await api.POST("/employees/{id}/change-kind", {
          params: { path: { id } },
          body,
          headers: companyHeaders(companyId),
        }),
      ).data,
  );
}

export function useRemoveEmployee() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (id: string) =>
      dataOf(await api.DELETE("/employees/{id}", { params: { path: { id } } })).data,
    onSuccess: async (_data, id) => {
      await queryClient.invalidateQueries({ queryKey: staffKeys.all, refetchType: "none" });
      await queryClient.refetchQueries({
        queryKey: staffKeys.all,
        type: "active",
        predicate: (query) => !query.queryKey.includes(id),
      });
    },
  });
}

export function usePartnerOf(partnerId: string, { enabled = true } = {}) {
  return useQuery({ ...partnerQueryOptions(partnerId), enabled });
}

export async function findPartnerByDocument(
  document: string,
  companyId: string | undefined,
  signal?: AbortSignal,
): Promise<Partner | null> {
  const page = dataOf(
    await api.GET("/partners", {
      params: { query: { search: document, per_page: 5 } },
      headers: companyHeaders(companyId),
      signal,
    }),
  );
  return page.data.find((partner) => partner.document?.toUpperCase() === document) ?? null;
}

export function useSavePartner() {
  const queryClient = useQueryClient();
  const { companyId, send, renew } = useRegisterKey(REGISTER_PARTNER_PATH, EMPLOYEE_PARTNER_FORM);
  return useMutation({
    mutationFn: async (input: { existing: Partner | null; document: string; name: string; phone: string | null }) => {
      if (!input.existing) {
        const body = { document: input.document, name: input.name, ...(input.phone ? { phone: input.phone } : {}), types: ["employee" as PartnerType] };
        return send(async (key) =>
          dataOf(
            await api.POST(REGISTER_PARTNER_PATH, {
              body,
              params: { header: { "Idempotency-Key": key } },
              headers: companyHeaders(companyId),
            }),
          ).data,
        );
      }
      renew();
      if (input.existing.types.includes("employee")) return input.existing;
      return dataOf(
        await api.PATCH("/partners/{id}", {
          params: { path: { id: input.existing.id } },
          body: { types: [...input.existing.types, "employee"] },
          headers: companyHeaders(companyId),
        }),
      ).data;
    },
    onSuccess: () => queryClient.invalidateQueries({ queryKey: partnerKeys.all }),
    onError: (error) => {
      if (mayHaveBeenSaved(error)) void queryClient.invalidateQueries({ queryKey: partnerKeys.all });
    },
  });
}

export async function fetchMembers(signal?: AbortSignal): Promise<Member[]> {
  return dataOf(await api.GET("/members", { params: { query: { per_page: 100 } }, signal })).data;
}

export function useMembers({ enabled = true } = {}) {
  return useQuery({ queryKey: memberKeys.all, queryFn: ({ signal }) => fetchMembers(signal), enabled });
}

export function useRegisterMember() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (contact: string) =>
      dataOf(await api.POST("/members", { body: { contact, role: "restricted", permissions: [] } })).data,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: memberKeys.all }),
  });
}
