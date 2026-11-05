import {
  keepPreviousData,
  queryOptions,
  useMutation,
  useQuery,
  useQueryClient,
} from "@tanstack/react-query";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { partnerKeys, partnerQueryOptions, type Partner, type PartnerType } from "@/lib/records/partners";

import { employeeKeys, memberKeys, staffKeys, type EmployeeListParams } from "./keys";

import type { Employee, EmployeeWithLaunches, EmploymentKind, SalaryBodyFields } from "./salary-types";

export type { Employee, EmployeeWithLaunches, EmploymentKind };
export type EmployeePage = Omit<components["schemas"]["EmployeeListBody"], "data"> & { data: Employee[] };
// The salary fields and `contractor` are not in schema.ts yet (see salary-types.ts).
export type RegisterEmployeeBody = Omit<components["schemas"]["RegisterEmployeeBody"], "kind"> &
  SalaryBodyFields & { kind?: EmploymentKind | null };
export type UpdateEmployeeBody = components["schemas"]["UpdateEmployeeBody"] & SalaryBodyFields;
export type Member = components["schemas"]["MemberDetailsData"];

export const EMPLOYEES_PAGE_SIZE = 100;

export async function fetchEmployees(params: EmployeeListParams, signal?: AbortSignal): Promise<EmployeePage> {
  return dataOf(await api.GET("/employees", { params: { query: params as never }, signal })) as EmployeePage;
}

export async function fetchEmployee(id: string, signal?: AbortSignal): Promise<Employee> {
  return dataOf(await api.GET("/employees/{id}", { params: { path: { id } }, signal })).data as Employee;
}

export async function fetchOwnEmployee(signal?: AbortSignal): Promise<Employee> {
  return dataOf(await api.GET("/employees/me", { signal })).data as Employee;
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

function useStaffMutation<TVariables, TResult>(mutationFn: (variables: TVariables) => Promise<TResult>) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: staffKeys.all }),
  });
}

export function useRegisterEmployee() {
  return useStaffMutation(
    async (body: RegisterEmployeeBody) =>
      dataOf(await api.POST("/employees", { body: body as never })).data as EmployeeWithLaunches,
  );
}

export function useUpdateEmployee(id: string) {
  return useStaffMutation(
    async (body: UpdateEmployeeBody) =>
      dataOf(await api.PATCH("/employees/{id}", { params: { path: { id } }, body: body as never })).data as EmployeeWithLaunches,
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

export function useRemoveEmployee() {
  return useStaffMutation(
    async (id: string) => dataOf(await api.DELETE("/employees/{id}", { params: { path: { id } } })).data,
  );
}

export function usePartnerOf(partnerId: string, { enabled = true } = {}) {
  return useQuery({ ...partnerQueryOptions(partnerId), enabled });
}

export async function findPartnerByDocument(document: string, signal?: AbortSignal): Promise<Partner | null> {
  const page = dataOf(await api.GET("/partners", { params: { query: { search: document, per_page: 5 } }, signal }));
  return page.data.find((partner) => partner.document.toUpperCase() === document) ?? null;
}

export function useSavePartner() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (input: { existing: Partner | null; document: string; name: string; phone: string }) => {
      if (!input.existing) {
        const body = { document: input.document, name: input.name, phone: input.phone, types: ["employee" as PartnerType] };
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

export function useRemoveMember() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: async (memberId: string) =>
      dataOf(await api.DELETE("/members/{id}", { params: { path: { id: memberId } } })),
    onSuccess: () => queryClient.invalidateQueries({ queryKey: staffKeys.all }),
  });
}
