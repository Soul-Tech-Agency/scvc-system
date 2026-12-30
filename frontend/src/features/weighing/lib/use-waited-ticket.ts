import { ANOTHER_MODULE_WINDOW, SCHEDULED_JOB_WINDOW, useWaitWindow } from "@/lib/wait-window";

import { useTicket, type Ticket } from "../api/tickets";
import { SITUATION_LABELS, isWaiting, type Situation } from "./labels";
import { linksComplete } from "./ticket-view";

export function settledText(situation: Situation): string {
  return `Situação do ticket: ${SITUATION_LABELS[situation]}.`;
}

export function isWaitingForJob(ticket: Ticket): boolean {
  return ticket.stock_status === "awaiting_links" && linksComplete(ticket);
}

export function useWaitedTicket(id: string) {
  const stock = useWaitWindow(ANOTHER_MODULE_WINDOW);
  const job = useWaitWindow(SCHEDULED_JOB_WINDOW);
  const stockWhile = stock.refetchWhile<Ticket>(
    (data) =>
      isWaiting(data.stock_status) ||
      data.scale_removal?.status === "open" ||
      data.scale_removal?.status === "reverting",
  );
  const jobWhile = job.refetchWhile<Ticket>(isWaitingForJob);
  const ticket = useTicket(id, (query) => {
    const waitingStock = stockWhile(query);
    const waitingJob = jobWhile(query);
    return waitingStock !== false ? waitingStock : waitingJob;
  });
  const restart = () => {
    stock.restart();
    job.restart();
  };
  return { ticket, timedOut: stock.timedOut || job.timedOut, restart };
}
