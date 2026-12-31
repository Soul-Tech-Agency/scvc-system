import { useQuery } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { FINANCE_SCOPE } from "./finance-keys";

export const SHAREHOLDER_LIST_PATH = "/financeiro/posicao-de-socios";
export const SHAREHOLDER_LIST_TITLE = "Posição dos sócios";

export const shareholderListKey = [FINANCE_SCOPE, "shareholder-positions", "list"] as const;

export async function fetchShareholderPositions(signal?: AbortSignal) {
  return dataOf(await api.GET("/shareholder-positions", { signal })).data;
}

export function useIsShareholder(partnerId: string, { enabled }: { enabled: boolean }): boolean {
  const { data } = useQuery({
    queryKey: shareholderListKey,
    queryFn: ({ signal }) => fetchShareholderPositions(signal),
    enabled,
  });
  return data?.some((row) => row.partner_id === partnerId) ?? false;
}
