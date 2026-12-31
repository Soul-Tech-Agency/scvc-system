import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { settle, type Ticket } from "./tickets";

type Decision = { id: string; version: number; reason: string | null };

async function decide({ id, version, reason }: Decision): Promise<Ticket> {
  const params = { path: { id } };
  if (reason === null) {
    return dataOf(await api.POST("/manual-tickets/{id}/approve", { params, body: { version } })).data;
  }
  return dataOf(await api.POST("/manual-tickets/{id}/refuse", { params, body: { version, reason } })).data;
}

export function useDecideManualTicket() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: decide,
    onSuccess: (ticket) => settle(queryClient, ticket),
  });
}
