import createClient from "openapi-fetch";

import { API_BASE_URL, COMPANY_HEADER, apiMiddleware } from "./client";
import type { components } from "./schema";

type ErrorBody = components["schemas"]["ErrorBody"];
type PageMeta = components["schemas"]["PageMeta"];

type JsonResponse<T> = {
  headers: { [name: string]: unknown };
  content: { "application/json": T };
};

type CompanyHeader = { [COMPANY_HEADER]?: string };

export type MemberNameData = {
  user_id: string;
  name: string;
};

export type MemberNameListBody = {
  data: MemberNameData[];
  meta: PageMeta;
};

export type OwnEmployeeData = {
  id: string;
  name: string;
};

export type OwnEmployeeBody = {
  data: OwnEmployeeData;
};

type NoPathParameters = {
  query?: never;
  header?: never;
  path?: never;
  cookie?: never;
};

type UnusedMethods = {
  put?: never;
  post?: never;
  delete?: never;
  options?: never;
  head?: never;
  patch?: never;
  trace?: never;
};

export type PendingPaths = {
  "/member-names": UnusedMethods & {
    parameters: NoPathParameters;
    get: {
      parameters: {
        query?: { page?: number; per_page?: number; search?: string };
        header?: CompanyHeader;
        path?: never;
        cookie?: never;
      };
      requestBody?: never;
      responses: {
        200: JsonResponse<MemberNameListBody>;
        400: JsonResponse<ErrorBody>;
        401: JsonResponse<ErrorBody>;
        403: JsonResponse<ErrorBody>;
      };
    };
  };
  "/employees/me": UnusedMethods & {
    parameters: NoPathParameters;
    get: {
      parameters: {
        query?: never;
        header?: CompanyHeader;
        path?: never;
        cookie?: never;
      };
      requestBody?: never;
      responses: {
        200: JsonResponse<OwnEmployeeBody>;
        400: JsonResponse<ErrorBody>;
        401: JsonResponse<ErrorBody>;
        404: JsonResponse<ErrorBody>;
      };
    };
  };
};

export const pendingApi = createClient<PendingPaths>({
  baseUrl: API_BASE_URL,
  credentials: "include",
});
pendingApi.use(apiMiddleware);
