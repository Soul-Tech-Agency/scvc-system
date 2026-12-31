import { useMutation, useQueryClient } from "@tanstack/react-query";

import { api, dataOf } from "@/lib/api/client";
import type { components } from "@/lib/api/schema";

import { ticketKeys } from "./keys";

export type WithoutHarvestBody = components["schemas"]["WithoutHarvestBody"];
export type TicketChoice = components["schemas"]["TicketChoiceData"];

async function chooseWithoutHarvest(body: WithoutHarvestBody): Promise<TicketChoice[]> {
  return dataOf(await api.POST("/tickets/without-harvest", { body })).data;
}

export function useChooseWithoutHarvest() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: chooseWithoutHarvest,
    onSettled: () => queryClient.invalidateQueries({ queryKey: ticketKeys.all }),
  });
}
