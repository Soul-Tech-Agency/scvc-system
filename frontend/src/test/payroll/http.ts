import { createOpenApiHttp } from "openapi-msw";

import type { PayrollPaths } from "@/features/payroll/api/types";

import { API_URL } from "../msw/http";

export const payrollHttp = createOpenApiHttp<PayrollPaths>({ baseUrl: API_URL });
