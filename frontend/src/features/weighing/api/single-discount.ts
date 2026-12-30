import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";

import { settle, type Ticket } from "./tickets";

async function approveSingleDiscount(id: string, reason: string): Promise<Ticket> {
  return dataOf(await api.POST("/tickets/{id}/single-discount/approve", { params: { path: { id } }, body: { reason } }))
    .data;
}

export function useApproveSingleDiscount() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) => approveSingleDiscount(id, reason),
    onSuccess: (ticket) => settle(queryClient, ticket),
  });
}
