import createClient from "openapi-fetch";

import { API_BASE_URL, apiMiddleware } from "@/lib/api/client";

import type { SplitPaths } from "./paths";

export const splitApi = createClient<SplitPaths>({ baseUrl: API_BASE_URL, credentials: "include" });
splitApi.use(apiMiddleware);
