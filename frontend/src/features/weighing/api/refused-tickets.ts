import { keepPreviousData, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect, useRef, useState } from "react";

import { ApiError } from "@/lib/api/api-error";
import { api, dataOf } from "@/lib/api/client";
import { LOST_ANSWER_CODE, isLostAnswer } from "@/lib/api/register-key";
import type { components } from "@/lib/api/schema";
import { SCHEDULED_JOB_WINDOW } from "@/lib/wait-window";

import { ticketKeys, type RefusedTicketListParams } from "./keys";
import { settle, ticketQueryOptions, useRepostTicket, type Ticket } from "./tickets";

export type RefusedLoad = components["schemas"]["RefusedTicketData"];
export type RefusedLoadPage = components["schemas"]["RefusedTicketListBody"];

export const REFUSED_PER_PAGE = 100;
const MAY_HAVE_BEEN_SENT =
  "Não recebemos a resposta. O ticket pode ter sido enviado: confira na lista antes de relançar.";

export async function fetchRefusedTickets(
  params: RefusedTicketListParams,
  signal?: AbortSignal,
): Promise<RefusedLoadPage> {
  return dataOf(await api.GET("/tickets/refused", { params: { query: params }, signal }));
}

export function useRefusedTickets(page: number) {
  const params: RefusedTicketListParams = { page, per_page: REFUSED_PER_PAGE };
  return useQuery({
    queryKey: ticketKeys.refused(params),
    queryFn: ({ signal }) => fetchRefusedTickets(params, signal),
    placeholderData: keepPreviousData,
  });
}

export function useRepostLoad() {
  const queryClient = useQueryClient();
  const repost = useRepostTicket();
  const onPage = useRef(false);
  const [waiting, setWaiting] = useState<readonly Ticket[]>([]);

  useEffect(() => {
    onPage.current = true;
    return () => {
      onPage.current = false;
    };
  }, []);

  const post = async (id: string): Promise<Ticket> => {
    try {
      return await repost.mutateAsync({ id, body: {} });
    } catch (error) {
      void queryClient.invalidateQueries({ queryKey: ticketKeys.lists() });
      if (!isLostAnswer(error)) throw error;
      throw new ApiError({ status: 0, code: LOST_ANSWER_CODE, message: MAY_HAVE_BEEN_SENT });
    }
  };

  const follow = async (sent: Ticket): Promise<Ticket | null | undefined> => {
    setWaiting((current) => [...current, sent]);
    let answer: Ticket | null = null;
    for (let tries = 0; answer === null && tries < SCHEDULED_JOB_WINDOW.maxTries; tries += 1) {
      await new Promise((resolve) => setTimeout(resolve, SCHEDULED_JOB_WINDOW.intervalMs));
      if (!onPage.current) return undefined;
      const read = await queryClient.fetchQuery({ ...ticketQueryOptions(sent.id), staleTime: 0 }).catch(() => null);
      if (read && read.stock_status !== "requested") answer = read;
    }
    if (!onPage.current) return undefined;
    await (answer ? settle(queryClient, answer) : queryClient.invalidateQueries({ queryKey: ticketKeys.lists() }));
    setWaiting((current) => current.filter(({ id }) => id !== sent.id));
    return answer;
  };

  return { waiting, follow, post };
}
