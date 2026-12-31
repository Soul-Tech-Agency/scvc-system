"use client";

import { Info, TriangleAlert } from "lucide-react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { formatCalendarDate } from "@/lib/formatters";
import { formatQuantity } from "@/lib/units";

import { usePurchases } from "../api/purchases";
import { purchasePath } from "../lib/paths";
import type { PurchaseTicket } from "../lib/purchase-from-ticket";
import { OtherTabLink } from "./purchase-above-balance";

const SHOWN_PURCHASES = 3;
const READ_PURCHASES = 20;

const TEXTS = {
  notFound: "Ticket não encontrado.",
  unreadable: "Não foi possível ler o ticket.",
  reading: "Carregando…",
  seePurchase: "Ver a compra",
};

export function TicketNotFound() {
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>{TEXTS.notFound}</AlertDescription>
    </Alert>
  );
}

export function TicketUnreadable({ reading, onRetry }: { reading: boolean; onRetry: () => void }) {
  return <ErrorAlert message={reading ? TEXTS.reading : TEXTS.unreadable} onRetry={onRetry} />;
}

export function AlreadySoldNotice({ ticket }: { ticket: PurchaseTicket }) {
  const purchases = usePurchases({
    producer_id: ticket.producer,
    product_id: ticket.product,
    from: ticket.weighedOn,
    page: 1,
    per_page: READ_PURCHASES,
  });
  const sold = (purchases.data?.data ?? [])
    .filter(({ status }) => status === "pending" || status === "priced")
    .slice(0, SHOWN_PURCHASES);
  if (sold.length === 0) return null;
  return (
    <Alert variant="info" role="status">
      <Info aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-1 tabular-nums">
        <span>{`${ticket.producerName} já vendeu ${ticket.productName} desde ${formatCalendarDate(ticket.weighedOn)}:`}</span>
        <ul>
          {sold.map((purchase) => (
            <li key={purchase.id} className="flex flex-wrap items-center gap-x-2">
              <span>{`${formatQuantity(purchase.quantity, "sc")} em ${formatCalendarDate(purchase.purchased_on)}.`}</span>{" "}
              <OtherTabLink href={purchasePath(purchase.id)}>{TEXTS.seePurchase}</OtherTabLink>
            </li>
          ))}
        </ul>
      </AlertDescription>
    </Alert>
  );
}
