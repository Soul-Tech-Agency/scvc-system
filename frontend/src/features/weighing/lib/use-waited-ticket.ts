import { ANOTHER_MODULE_WINDOW, SCHEDULED_JOB_WINDOW, useWaitWindow } from "@/lib/wait-window";

import { useTicket, type StockStatus, type Ticket } from "../api/tickets";
import { STOCK_STATUS_LABELS, isWaiting } from "./labels";
import { linksComplete } from "./ticket-view";

export function settledText(status: StockStatus): string {
  return `Situação do ticket: ${STOCK_STATUS_LABELS[status]}.`;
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
