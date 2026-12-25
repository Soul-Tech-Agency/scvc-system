"use client";

import { ExternalLink, LinkedText } from "@/components/shared/external-link";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { formatMoney } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";

import type { PurchaseRequest, Quote } from "../api/purchase-requests";
import { perUnit, quantityText, requestSummary } from "../lib/labels";

export type QuoteAction = { label: string; variant?: "default" | "outline" | "destructive"; onSelect: () => void };

export function QuoteSheet({
  request,
  quote,
  badges,
  actions,
  open,
  onOpenChange,
  onCloseAutoFocus,
}: {
  request: PurchaseRequest;
  quote: Quote | null;
  badges: React.ReactNode;
  actions: readonly QuoteAction[];
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const per = perUnit(request.unit);
  return (
    <Sheet open={open} onOpenChange={onOpenChange}>
      <SheetContent side={isDesktop ? "right" : "bottom"} onCloseAutoFocus={onCloseAutoFocus}>
        <SheetHeader className="pr-12">
          <SheetTitle>{quote?.store_name}</SheetTitle>
          <SheetDescription>{requestSummary(request)}</SheetDescription>
          <span className="flex flex-wrap gap-2">{badges}</span>
        </SheetHeader>
        {quote ? (
          <div className="px-4">
            <LabeledValueList>
              <LabeledValue label="Produto ou modelo" value={quote.model} />
              <LabeledValue label="Preço por unidade" value={`${formatMoney(quote.product_unit_price)} ${per}`} />
              <LabeledValue label="Mão de obra" value={`${formatMoney(quote.service_unit_price)} ${per}`} />
              <LabeledValue label="Frete" value={formatMoney(quote.freight)} />
              {quote.quantity === null ? null : (
                <LabeledValue label="Quantidade nesta loja" value={quantityText({ quantity: quote.quantity, unit: request.unit })} />
              )}
              <LabeledValue
                label={quote.freight > 0 ? "Total com frete" : "Total"}
                value={<span className="font-semibold tabular-nums">{formatMoney(quote.total)}</span>}
              />
              <LabeledValue label="Link" value={quote.link ? <ExternalLink address={quote.link} /> : null} />
              <LabeledValue label="Anotação" value={quote.notes ? <LinkedText text={quote.notes} /> : null} />
            </LabeledValueList>
          </div>
        ) : null}
        {actions.length > 0 ? (
          <SheetFooter>
            {actions.map((action) => (
              <Button key={action.label} type="button" variant={action.variant ?? "outline"} className="h-11" onClick={action.onSelect}>
                {action.label}
              </Button>
            ))}
          </SheetFooter>
        ) : null}
      </SheetContent>
    </Sheet>
  );
}
