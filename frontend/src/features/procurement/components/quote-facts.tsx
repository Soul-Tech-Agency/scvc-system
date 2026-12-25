import { ExternalLink, LinkedText } from "@/components/shared/external-link";
import { formatMoney } from "@/lib/formatters";

import type { PurchaseRequest, Quote } from "../api/purchase-requests";
import { quantityText } from "../lib/labels";

export function hasOwnTerms(quote: Quote): boolean {
  return quote.quantity !== null || quote.freight > 0;
}

export function QuoteFacts({ request, quote, model = true, notes = true }: { request: Pick<PurchaseRequest, "unit">; quote: Quote; model?: boolean; notes?: boolean }) {
  const lines = [
    model && quote.model ? quote.model : null,
    quote.quantity === null ? null : `Quantidade nesta loja: ${quantityText({ quantity: quote.quantity, unit: request.unit })}`,
    quote.freight > 0 ? `Frete: ${formatMoney(quote.freight)}` : null,
  ].filter((line) => line !== null);
  if (lines.length === 0 && !quote.link && !(notes && quote.notes)) return null;
  return (
    <span className="flex flex-col gap-0.5 text-sm text-muted-foreground tabular-nums">
      {lines.map((line) => (
        <span key={line} className="wrap-anywhere">
          {line}
        </span>
      ))}
      {quote.link ? <ExternalLink address={quote.link} label={`Link da ${quote.store_name}:`} className="self-start" /> : null}
      {notes && quote.notes ? <LinkedText text={`Anotação: ${quote.notes}`} /> : null}
    </span>
  );
}
