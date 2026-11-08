import { useQuery } from "@tanstack/react-query";
import createClient from "openapi-fetch";
import { z } from "zod";

import { API_BASE_URL, COMPANY_HEADER, apiMiddleware, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";
import { companyHeader, scopeKey, type RecordScope, type RequestScope } from "@/lib/records/scope";

type ErrorBody = components["schemas"]["ErrorBody"];

export type PersonKind = "member" | "employee";
export type PersonStatus = "active" | "terminated" | "removed";
export type PersonRef = { kind: PersonKind; id: string };

const statusSchema = z.enum(["active", "terminated", "removed"]);

// The defensive hidden shape `{kind: "employee", hidden: true}` (assistant, ADR 0021) is the only one that may
// omit fields; every other row must carry all of them, so a drifted contract fails loudly instead of defaulting.
const hiddenPerson = z
  .object({ kind: z.literal("employee"), hidden: z.literal(true) })
  .transform((person) => ({
    kind: person.kind,
    id: "",
    user_id: null,
    name: null,
    member: false,
    access: false,
    status: "active" as const,
    hidden: true as boolean | undefined,
  }));

const fullPerson = z.object({
  kind: z.enum(["member", "employee"]),
  id: z.string(),
  user_id: z.string().nullable(),
  name: z.string().nullable(),
  member: z.boolean(),
  access: z.boolean(),
  status: statusSchema,
  hidden: z.boolean().optional(),
});

export const responsibleSchema = z.union([hiddenPerson, fullPerson]);

export type Responsible = z.infer<typeof fullPerson>;

const hiddenRow = z
  .object({ kind: z.literal("employee"), hidden: z.literal(true) })
  .transform((row) => ({
    kind: row.kind,
    id: "",
    name: null,
    status: "active" as const,
    access: false,
    hidden: true as boolean | undefined,
    user_id: undefined as string | null | undefined,
    member: undefined as boolean | undefined,
  }));

const fullRow = z.object({
  kind: z.enum(["member", "employee"]),
  id: z.string(),
  name: z.string().nullable(),
  status: statusSchema,
  access: z.boolean(),
  hidden: z.boolean().optional(),
  user_id: z.string().nullable().optional(),
  member: z.boolean().optional(),
});

export const summaryRowSchema = z.union([hiddenRow, fullRow]);

export type PickerPerson = { kind: PersonKind; id: string; name: string; access: boolean };
export type PickerPeopleBody = { data: PickerPerson[] };

export const PEOPLE_PICKER_LIMIT = 20;

type JsonResponse<T> = { headers: { [name: string]: unknown }; content: { "application/json": T } };

type PeoplePaths = {
  "/tasks/people": {
    parameters: { query?: never; header?: never; path?: never; cookie?: never };
    get: {
      parameters: {
        query?: { search?: string };
        header?: { [COMPANY_HEADER]?: string };
        path?: never;
        cookie?: never;
      };
      requestBody?: never;
      responses: {
        200: JsonResponse<PickerPeopleBody>;
        400: JsonResponse<ErrorBody>;
        401: JsonResponse<ErrorBody>;
        403: JsonResponse<ErrorBody>;
      };
    };
    put?: never;
    post?: never;
    delete?: never;
    options?: never;
    head?: never;
    patch?: never;
    trace?: never;
  };
};

const peopleApi = createClient<PeoplePaths>({ baseUrl: API_BASE_URL, credentials: "include" });
peopleApi.use(apiMiddleware);

export const taskPeopleKeys = {
  all: ["tasks", "people"] as const,
  lists: () => [...taskPeopleKeys.all, "list"] as const,
  list: (search: string, scope?: RecordScope) => [...taskPeopleKeys.lists(), { search, ...scopeKey(scope) }] as const,
};

export async function fetchTaskPeople(search: string, { signal, ...scope }: RequestScope = {}): Promise<PickerPeopleBody> {
  const result = await peopleApi.GET("/tasks/people", {
    params: { query: search ? { search } : {}, header: companyHeader(scope) },
    signal,
  });
  return dataOf(result);
}

export function useTaskPeople(search: string, enabled: boolean, scope: RecordScope = {}) {
  return useQuery({
    queryKey: taskPeopleKeys.list(search, scope),
    queryFn: ({ signal }) => fetchTaskPeople(search, { ...scope, signal }),
    enabled,
  });
}

export const refOf = (person: Pick<Responsible, "kind" | "id">): PersonRef => ({ kind: person.kind, id: person.id });

export const sameRef = (a: PersonRef, b: PersonRef) => a.kind === b.kind && a.id === b.id;

export const refKey = (ref: PersonRef) => `${ref.kind}:${ref.id}`;

export function isCurrent(person: Pick<Responsible, "status" | "hidden">): boolean {
  return person.status === "active" && person.hidden !== true;
}

export function memberResponsible(userId: string, name: string): Responsible {
  return { kind: "member", id: userId, user_id: userId, name, member: true, access: true, status: "active" };
}
