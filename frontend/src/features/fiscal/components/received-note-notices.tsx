"use client";

import { TriangleAlert } from "lucide-react";

import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { formatCalendarDate } from "@/lib/formatters";
import type { Invoice } from "@/lib/records/invoices";

import { useFutureDelivery, type FutureDelivery } from "../api/future-delivery";
import type { ImportLinkSuggestion } from "../import/api-types";
import { invoiceHref } from "../lib/invoice-view";
import { LINK_SUGGESTION_TEXTS, LinkSuggestionAlert } from "./link-suggestion-alert";

export const FUTURE_DELIVERY_TEXTS = {
  bought: "Venda para entrega futura: a mercadoria vem em outras notas.",
  sold: "Venda para entrega futura: a mercadoria sai em outras notas.",
  neither: "Venda para entrega futura: a mercadoria é entregue em outras notas.",
  delivery: "Entrega de uma venda para entrega futura.",
  deliveryOfMissing: (number: string) => `Entrega da nota ${number}, que não está no sistema.`,
  samePurchase: (number: string) =>
    `A nota ${number}, desta mesma venda, já está em uma compra. Vincule esta nota à mesma compra.`,
  anotherPurchase: (number: string) =>
    `A nota ${number}, desta mesma venda, está em outra compra de insumos. Confira se a compra não foi registrada duas vezes.`,
} as const;

function saleText(companyRole: string | null): string {
  if (companyRole === "issuer") return FUTURE_DELIVERY_TEXTS.sold;
  return companyRole === "recipient" ? FUTURE_DELIVERY_TEXTS.bought : FUTURE_DELIVERY_TEXTS.neither;
}

function FutureDeliveryLine({ sale }: { sale: FutureDelivery }) {
  if (sale.kind === "invoice") return <p>{saleText(sale.company_role)}</p>;
  if (sale.kind !== "trip") return null;
  const note = sale.invoice_note;
  if (!note) return <p>{FUTURE_DELIVERY_TEXTS.delivery}</p>;
  if (!note.id) return <p>{FUTURE_DELIVERY_TEXTS.deliveryOfMissing(note.number)}</p>;
  return (
    <p>
      Entrega da <TextLink href={invoiceHref({ id: note.id })}>{`nota ${note.number}`}</TextLink>
    </p>
  );
}

export function ReceivedNoteNotices({
  invoice,
  byValue,
  onLinked,
  onRefresh,
}: {
  invoice: Invoice;
  byValue: ImportLinkSuggestion | null;
  onLinked: () => void;
  onRefresh: () => void;
}) {
  const { sale, samePurchase, isLoading } = useFutureDelivery(invoice.id);
  const saleNote = sale?.invoice_note ?? null;
  const canSuggest = !invoice.operation_id && !isLoading;
  return (
    <>
      {sale ? <FutureDeliveryLine sale={sale} /> : null}
      {saleNote && sale?.another_input_purchase ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{FUTURE_DELIVERY_TEXTS.anotherPurchase(saleNote.number)}</AlertDescription>
        </Alert>
      ) : null}
      {canSuggest && saleNote && samePurchase ? (
        <LinkSuggestionAlert
          key={samePurchase.id}
          invoice={invoice}
          link={samePurchase}
          onLinked={onLinked}
          onRefresh={onRefresh}
        >
          {FUTURE_DELIVERY_TEXTS.samePurchase(saleNote.number)}
        </LinkSuggestionAlert>
      ) : canSuggest && byValue ? (
        <LinkSuggestionAlert
          key={byValue.id}
          invoice={invoice}
          link={byValue}
          onLinked={onLinked}
          onRefresh={onRefresh}
        >
          {byValue.label} · <span className="tabular-nums">{formatCalendarDate(byValue.date)}</span>
          {`: ${LINK_SUGGESTION_TEXTS.reason}`}
        </LinkSuggestionAlert>
      ) : null}
    </>
  );
}
