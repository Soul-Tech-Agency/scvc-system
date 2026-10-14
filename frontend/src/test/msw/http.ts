import { createOpenApiHttp } from "openapi-msw";

import type { paths } from "@/lib/api/schema";

export const API_URL = process.env.NEXT_PUBLIC_API_URL ?? "";

export const http = createOpenApiHttp<paths>({ baseUrl: API_URL });
