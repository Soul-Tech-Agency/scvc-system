import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { settle, type Ticket } from "./tickets";

async function checkWeight(id: string, grossWeightKg: number): Promise<Ticket> {
  return dataOf(
    await api.POST("/tickets/{id}/weight-check", {
      params: { path: { id } },
      body: { gross_weight_kg: grossWeightKg },
    }),
  ).data;
}

export function useCheckWeight() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, grossWeightKg }: { id: string; grossWeightKg: number }) => checkWeight(id, grossWeightKg),
    onSuccess: (ticket) => settle(queryClient, ticket),
  });
}
