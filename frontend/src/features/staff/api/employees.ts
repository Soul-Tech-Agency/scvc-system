import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { ownEmployeeKeys } from "@/lib/account/employee-link";
import { ACCESS_CHECK_INTERVAL } from "@/lib/account/queries";
import { api, dataOf } from "@/lib/api/client";
import { isApiError } from "@/lib/api/api-error";
import type { components } from "@/lib/api/schema";
import { partnerKeys, partnerQueryOptions, type Partner, type PartnerType } from "@/lib/records/partners";

import { salaryChangeOf } from "./salary-change";
import { employeeKeys, memberKeys, staffKeys, type EmployeeListParams } from "./keys";

export type Employee = components["schemas"]["EmployeeData"];
export type EmployeePage = components["schemas"]["EmployeeListBody"];
export type EmploymentKind = components["schemas"]["EmploymentKindData"];
export type RegisterEmployeeBody = components["schemas"]["RegisterEmployeeBody"];
export type UpdateEmployeeBody = components["schemas"]["UpdateEmployeeBody"];
export type EmployeeWithLaunches = Employee;
export type Member = components["schemas"]["MemberDetailsData"];

export const NOT_ADMITTED_YET = "not_admitted_yet";
export const EMPLOYEES_PAGE_SIZE = 100;

export async function fetchEmployees(params: EmployeeListParams, signal?: AbortSignal): Promise<EmployeePage> {
  return dataOf(await api.GET("/employees", { params: { query: params }, signal }));
}

export async function fetchEmployee(id: string, signal?: AbortSignal): Promise<Employee> {
  return dataOf(await api.GET("/employees/{id}", { params: { path: { id } }, signal })).data;
}

export async function fetchOwnEmployee(signal?: AbortSignal): Promise<Employee> {
  return dataOf(await api.GET("/employees/me", { signal })).data;
}

export function employeeQueryOptions(id: string) {
  return queryOptions({
    queryKey: employeeKeys.detail(id),
    queryFn: ({ signal }) => fetchEmployee(id, signal),
  });
}

export function useEmployees(params: EmployeeListParams, { enabled = true } = {}) {
  return useQuery({
    queryKey: employeeKeys.list(params),
    queryFn: ({ signal }) => fetchEmployees(params, signal),
    placeholderData: keepPreviousData,
    enabled,
  });
}

export function useEmployee(id: string) {
  return useQuery(employeeQueryOptions(id));
}

export function useOwnEmployee() {
  const companyId = useActiveCompany()?.company.id ?? "";
  return useQuery({
    queryKey: employeeKeys.own(companyId),
    queryFn: ({ signal }) => fetchOwnEmployee(signal),
    retry: false,
  });
}

export function useWaitForTheLink(stillWaiting: (error: unknown) => boolean) {
  const companyId = useActiveCompany()?.company.id ?? "";
  const queryClient = useQueryClient();
  useQuery({
    queryKey: [...employeeKeys.own(companyId), "waiting"],
    queryFn: async ({ signal }) => {
      try {
        await fetchOwnEmployee(signal);
      } catch (error) {
        if (stillWaiting(error)) return true;
        if (!isApiError(error) || error.code !== NOT_ADMITTED_YET) throw error;
      }
      void queryClient.invalidateQueries({ queryKey: ownEmployeeKeys.all });
      void queryClient.invalidateQueries({ queryKey: employeeKeys.own(companyId), exact: true });
      return false;
    },
    initialData: true,
    staleTime: Infinity,
    retry: false,
    refetchInterval: ACCESS_CHECK_INTERVAL,
    refetchOnWindowFocus: "always",
  });
}

function useStaffMutation<TVariables, TResult>(mutationFn: (variables: TVariables) => Promise<TResult>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: staffKeys.all }),
  });
}

export function useRegisterEmployee() {
  return useStaffMutation(
    async (body: RegisterEmployeeBody) => dataOf(await api.POST("/employees", { body })).data,
  );
}

export function useUpdateEmployee(id: string) {
  return useStaffMutation(async (body: UpdateEmployeeBody) => {
    const answer = dataOf(await api.PATCH("/employees/{id}", { params: { path: { id } }, body }));
    return { employee: answer.data, change: salaryChangeOf(answer.data) };
  });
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

export async function findPartnerByDocument(document: string, signal?: AbortSignal): Promise<Partner | null> {
  const page = dataOf(await api.GET("/partners", { params: { query: { search: document, per_page: 5 } }, signal }));
  return page.data.find((partner) => partner.document?.toUpperCase() === document) ?? null;
}

export function useSavePartner() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (input: { existing: Partner | null; document: string; name: string; phone: string | null }) => {
      if (!input.existing) {
        const body = { document: input.document, name: input.name, ...(input.phone ? { phone: input.phone } : {}), types: ["employee" as PartnerType] };
        return dataOf(await api.POST("/partners", { body })).data;
      }
      if (input.existing.types.includes("employee")) return input.existing;
      return dataOf(
        await api.PATCH("/partners/{id}", {
          params: { path: { id: input.existing.id } },
          body: { types: [...input.existing.types, "employee"] },
        }),
      ).data;
    },
    onSuccess: () => queryClient.invalidateQueries({ queryKey: partnerKeys.all }),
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
