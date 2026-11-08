import createClient from "openapi-fetch";

import { API_BASE_URL, apiMiddleware } from "@/lib/api/client";

import type { PartnerPaths } from "./paths";

export const partnerApi = createClient<PartnerPaths>({ baseUrl: API_BASE_URL, credentials: "include" });
partnerApi.use(apiMiddleware);
