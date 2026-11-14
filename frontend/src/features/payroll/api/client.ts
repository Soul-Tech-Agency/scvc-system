import { API_BASE_URL, createApiClient } from "@/lib/api/client";

import type { PayrollPaths } from "./types";

export const payrollApi = createApiClient<PayrollPaths>(API_BASE_URL);
