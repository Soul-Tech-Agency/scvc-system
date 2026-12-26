"use client";

import { useRef } from "react";

import { ExternalLink, LinkedText } from "@/components/shared/external-link";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import type { AskBeforeClosing } from "@/components/shared/record-files";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent, SheetDescription, SheetFooter, SheetHeader, SheetTitle } from "@/components/ui/sheet";
import { formatMoney } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";
import { useReturnFocus } from "@/lib/use-return-focus";

import type { PurchaseRequest, Quote } from "../api/purchase-requests";
import { perUnit, quantityText, requestSummary } from "../lib/labels";
import { QuoteFiles } from "./quote-files";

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
  const files = useRef<AskBeforeClosing>(null);
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const leave = (go: () => void) => (files.current ? files.current(go) : go());
  return (
    <Sheet open={open} onOpenChange={(next) => (next ? onOpenChange(true) : leave(() => onOpenChange(false)))}>
      <SheetContent
        side={isDesktop ? "right" : "bottom"}
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <SheetHeader className="pr-12">
          <SheetTitle>{quote?.store_name}</SheetTitle>
          <SheetDescription>{requestSummary(request)}</SheetDescription>
          <span className="flex flex-wrap gap-2">{badges}</span>
        </SheetHeader>
        {quote ? (
          <div className="flex flex-col gap-6 px-4">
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
            <QuoteFiles key={quote.id} requestId={request.id} quoteId={quote.id} closeRef={files} />
          </div>
        ) : null}
        {actions.length > 0 ? (
          <SheetFooter>
            {actions.map((action) => (
              <Button key={action.label} type="button" variant={action.variant ?? "outline"} className="h-11" onClick={() => leave(action.onSelect)}>
                {action.label}
              </Button>
            ))}
          </SheetFooter>
        ) : null}
      </SheetContent>
    </Sheet>
  );
}
