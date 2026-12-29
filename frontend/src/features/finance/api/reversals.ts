import { API_BASE_URL, createApiClient } from "@/lib/api/client";
import type { paths } from "@/lib/api/schema";

export type Reversal = { id: string; reason: string };

type WithReason<TPath extends "/settlements/{id}" | "/intercompany-payments/{id}"> = {
  parameters: { query?: never; header?: never; path: { id: string }; cookie?: never };
  delete: {
    parameters: { query?: never; header?: never; path: { id: string }; cookie?: never };
    requestBody: { content: { "application/json": { reason: string } } };
    responses: paths[TPath]["delete"]["responses"];
  };
};

type ReversalPaths = {
  "/settlements/{id}": WithReason<"/settlements/{id}">;
  "/intercompany-payments/{id}": WithReason<"/intercompany-payments/{id}">;
};

export const reversalApi = createApiClient<ReversalPaths>(API_BASE_URL);
