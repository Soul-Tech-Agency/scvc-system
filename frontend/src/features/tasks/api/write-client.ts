import createClient from "openapi-fetch";

import { API_BASE_URL, COMPANY_HEADER, apiMiddleware } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import type { PersonRef } from "./people";


type ErrorBody = components["schemas"]["ErrorBody"];
type Json<T> = { headers: { [name: string]: unknown }; content: { "application/json": T } };
type Data<T> = { data: T };

export type TaskWriteBody = Omit<components["schemas"]["RegisterTaskBody"], "responsible_ids"> & { responsibles: PersonRef[] };
export type TaskPatchBody = Omit<components["schemas"]["UpdateTaskBody"], "responsible_ids"> & { responsibles?: PersonRef[] };
export type ActionWriteBody = Omit<components["schemas"]["ActionBody"], "responsible_ids"> & { responsibles: PersonRef[] };
export type ObservationWriteBody = Omit<components["schemas"]["RegisterObservationBody"], "action"> & { action?: ActionWriteBody };
export type ObservationPatchBody = Omit<components["schemas"]["UpdateObservationBody"], "action"> & { action?: ActionWriteBody };

export type SectorWriteBody = Omit<components["schemas"]["RegisterSectorBody"], "caretaker_ids"> & { caretakers: PersonRef[] };
export type SectorPatchBody = Omit<components["schemas"]["UpdateSectorBody"], "caretaker_ids"> & { caretakers?: PersonRef[] };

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
  parameters: { query?: never; header?: Header & { "Idempotency-Key"?: string }; path?: never; cookie?: never };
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
  "/sectors": Absent & { get?: never; patch?: never; post: Create<SectorWriteBody, components["schemas"]["SectorData"]> };
  "/sectors/{id}": Absent & { get?: never; post?: never; patch: Patch<SectorPatchBody, components["schemas"]["SectorData"]> };
  "/observations": Absent & { get?: never; patch?: never; post: Create<ObservationWriteBody, components["schemas"]["ObservationData"]> };
  "/observations/{id}": Absent & { get?: never; post?: never; patch: Patch<ObservationPatchBody, components["schemas"]["ObservationData"]> };
};

export const writeApi = createClient<WritePaths>({ baseUrl: API_BASE_URL, credentials: "include" });
writeApi.use(apiMiddleware);
