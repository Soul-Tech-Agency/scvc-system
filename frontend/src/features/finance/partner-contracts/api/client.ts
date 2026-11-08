import createClient from "openapi-fetch";

import { API_BASE_URL, apiMiddleware } from "@/lib/api/client";

import type { PartnerPaths } from "./paths";

/** Typed client for the partner contract routes, until they are part of the generated schema. */
export const partnerApi = createClient<PartnerPaths>({ baseUrl: API_BASE_URL, credentials: "include" });
partnerApi.use(apiMiddleware);
