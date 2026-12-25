import { formatMoney } from "@/lib/formatters";

import type { PurchaseRequest, Quote } from "../api/purchase-requests";
import { quantityText } from "./labels";

export type RequestChange = { id: string; label: string; value: string | null };

const QUOTE_FIELDS: readonly { label: string; read: (quote: Quote) => string | null }[] = [
  { label: "Loja", read: (quote) => quote.store_name },
  { label: "Link", read: (quote) => quote.link },
  { label: "Produto ou modelo", read: (quote) => quote.model },
  { label: "Preço por unidade", read: (quote) => formatMoney(quote.product_unit_price) },
  { label: "Mão de obra", read: (quote) => formatMoney(quote.service_unit_price) },
  { label: "Frete", read: (quote) => formatMoney(quote.freight) },
  { label: "Quantidade nesta loja", read: (quote) => quote.quantity },
  { label: "Anotação", read: (quote) => quote.notes },
  { label: "Total", read: (quote) => formatMoney(quote.total) },
];

export function changesBetween(before: PurchaseRequest, after: PurchaseRequest, quoteId: string | null): RequestChange[] {
  const changes: RequestChange[] = [];
  const add = (id: string, label: string, value: string | null) => changes.push({ id, label, value });
  const old = before.quotes ?? [];
  const current = after.quotes ?? [];
  if (before.item !== after.item) add("item", "O que comprar", after.item);
  if (quantityText(before) !== quantityText(after)) add("quantity", "Quantidade", quantityText(after));
  for (const quote of current) {
    const was = old.find((item) => item.id === quote.id);
    if (was && quote.id === quoteId) {
      for (const { label, read } of QUOTE_FIELDS) if (read(was) !== read(quote)) add(label, label, read(quote));
    } else if (!was || was.total !== quote.total || was.store_name !== quote.store_name) {
      add(quote.id, quote.store_name, formatMoney(quote.total));
    }
  }
  for (const quote of old) {
    if (!current.some((item) => item.id === quote.id)) add(quote.id, quote.store_name, "Cotação removida");
  }
  const marked = current.find((quote) => quote.id === after.mark?.quote_id);
  if (marked && before.mark?.quote_id !== marked.id) add("mark", "Escolhida", marked.store_name);
  return changes;
}
