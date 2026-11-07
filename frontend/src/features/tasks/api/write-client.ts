import createClient from "openapi-fetch";

import { API_BASE_URL, COMPANY_HEADER, apiMiddleware } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import type { PersonRef } from "./people";

// Writes whose bodies ADR 0021 changed (`responsibles` replaces `responsible_ids`). The request bodies are
// typed here, so a wrong body fails tsc; the responses keep the generated shapes and go through api/wire.ts.

type ErrorBody = components["schemas"]["ErrorBody"];
type Json<T> = { headers: { [name: string]: unknown }; content: { "application/json": T } };
type Data<T> = { data: T };

export type TaskWriteBody = Omit<components["schemas"]["RegisterTaskBody"], "responsible_ids"> & { responsibles: PersonRef[] };
export type TaskPatchBody = Omit<components["schemas"]["UpdateTaskBody"], "responsible_ids"> & { responsibles?: PersonRef[] };
export type ActionWriteBody = Omit<components["schemas"]["ActionBody"], "responsible_ids"> & { responsibles: PersonRef[] };
export type ObservationWriteBody = Omit<components["schemas"]["RegisterObservationBody"], "action"> & { action?: ActionWriteBody };
export type ObservationPatchBody = Omit<components["schemas"]["UpdateObservationBody"], "action"> & { action?: ActionWriteBody };

type Errors = {
  400: Json<ErrorBody>;
  401: Json<ErrorBody>;
  403: Json<ErrorBody>;
  404: Json<ErrorBody>;
  409: Json<ErrorBody>;
  422: Json<ErrorBody>;
};

type Header = { [COMPANY_HEADER]?: string };

type Create<Body, Reply> = {
  parameters: { query?: never; header?: Header; path?: never; cookie?: never };
  requestBody: { content: { "application/json": Body } };
  responses: { 200: Json<Data<Reply>>; 201: Json<Data<Reply>> } & Errors;
};

type Patch<Body, Reply> = {
  parameters: { query?: never; header?: Header; path: { id: string }; cookie?: never };
  requestBody: { content: { "application/json": Body } };
  responses: { 200: Json<Data<Reply>> } & Errors;
};

type Absent = { put?: never; delete?: never; options?: never; head?: never; trace?: never; parameters: { query?: never; header?: never; path?: never; cookie?: never } };

type WritePaths = {
  "/tasks": Absent & { get?: never; patch?: never; post: Create<TaskWriteBody, components["schemas"]["TaskData"]> };
  "/tasks/{id}": Absent & { get?: never; post?: never; patch: Patch<TaskPatchBody, components["schemas"]["TaskData"]> };
  "/observations": Absent & { get?: never; patch?: never; post: Create<ObservationWriteBody, components["schemas"]["ObservationData"]> };
  "/observations/{id}": Absent & { get?: never; post?: never; patch: Patch<ObservationPatchBody, components["schemas"]["ObservationData"]> };
};

export const writeApi = createClient<WritePaths>({ baseUrl: API_BASE_URL, credentials: "include" });
writeApi.use(apiMiddleware);
