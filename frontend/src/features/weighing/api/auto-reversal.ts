import { useMutation, useQueryClient } from "@tanstack/react-query";

import { API_BASE_URL, createApiClient, dataOf } from "@/lib/api/client";

import { scaleKeys } from "./keys";
import type { Scale } from "./scales";

export type AutoReversal = {
  enabled: boolean;
  since: string | null;
  enabled_by_user_id: string | null;
  enabled_by_name: string | null;
  daily_cap: number;
  used_last_24h: number;
};

export type ScaleWithAutoReversal = Scale & { auto_reversal?: AutoReversal };

type AutoReversalPaths = {
  "/scales/{id}/auto-reversal": {
    parameters: { query?: never; header?: never; path: { id: string }; cookie?: never };
    put: {
      parameters: { query?: never; header?: never; path: { id: string }; cookie?: never };
      requestBody: { content: { "application/json": { enabled: boolean } } };
      responses: {
        200: {
          headers: { [name: string]: unknown };
          content: { "application/json": { data: ScaleWithAutoReversal } };
        };
      };
    };
  };
};

const client = createApiClient<AutoReversalPaths>(API_BASE_URL);

function hasAutoReversal(scale: Scale): scale is ScaleWithAutoReversal {
  return "auto_reversal" in scale;
}

export function autoReversalOf(scale: Scale): AutoReversal | null {
  return hasAutoReversal(scale) ? (scale.auto_reversal ?? null) : null;
}

export async function setScaleAutoReversal(id: string, enabled: boolean): Promise<ScaleWithAutoReversal> {
  return dataOf(
    await client.PUT("/scales/{id}/auto-reversal", { params: { path: { id } }, body: { enabled } }),
  ).data;
}

export function useSetScaleAutoReversal(id: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (enabled: boolean) => setScaleAutoReversal(id, enabled),
    onSuccess: (scale) => {
      queryClient.setQueryData(scaleKeys.detail(id), scale);
      return queryClient.invalidateQueries({ queryKey: scaleKeys.lists() });
    },
  });
}
