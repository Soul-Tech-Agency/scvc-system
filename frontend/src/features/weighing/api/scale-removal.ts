import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { ticketKeys } from "./keys";
import type { Ticket } from "./tickets";

export type ScaleRemoval = components["schemas"]["ScaleRemovalData"];

export async function keepTicketOnSystem(id: string): Promise<Ticket> {
  return dataOf(await api.POST("/tickets/{id}/scale-removal/keep", { params: { path: { id } } })).data;
}

export function useKeepTicketOnSystem() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: keepTicketOnSystem,
    onSuccess: (ticket) => {
      queryClient.setQueryData(ticketKeys.detail(ticket.id), ticket);
      return queryClient.invalidateQueries({ queryKey: ticketKeys.lists() });
    },
  });
}
