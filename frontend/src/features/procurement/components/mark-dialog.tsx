"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import type { FormEvent } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Textarea } from "@/components/ui/textarea";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useMark, type PurchaseRequest, type Quote } from "../api/purchase-requests";
import { TEXT_MAX, cheaperText, requestSummary } from "../lib/labels";
import type { RequestChange } from "../lib/request-changes";
import { useFrozenRequest } from "../lib/use-frozen-request";
import { optionalText } from "../schemas/procurement-schemas";
import { BACK_LABEL, CONFLICT_SHOWN, ChangedAlert, StaleAlert, useStaleError } from "./stale-alert";

const markSchema = z.object({ reason: optionalText });
type MarkValues = z.input<typeof markSchema>;

const API_ERRORS: ApiErrorOptions<MarkValues> = { fallback: "toast", codes: CONFLICT_SHOWN };

type Props = {
  request: PurchaseRequest;
  quote: Quote;
  changes: readonly RequestChange[];
  onDone?: (saved: PurchaseRequest) => void;
  onClose: () => void;
  onRefresh: (keep: boolean) => void;
};

function MarkForm({ request, quote, changes, onDone, onClose, onRefresh }: Props) {
  const mark = useMark(request.id);
  const stale = useStaleError({ version: request.version, keepsForm: true });
  const form = useForm<MarkValues>({
    resolver: zodResolver(markSchema),
    defaultValues: { reason: request.mark?.quote_id === quote.id ? (request.mark.reason ?? "") : "" },
  });
  const cheaper = quote.lowest ? null : cheaperText(request.quotes ?? []);

  const onSubmit = async ({ reason }: MarkValues) => {
    await stale.run(async () => {
      const saved = await mark.mutateAsync({ quote_id: quote.id, version: request.version, ...(reason ? { reason } : {}) });
      notify.success("Cotação escolhida.");
      onDone?.(saved);
      onClose();
    });
  };

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      <LabeledValueList>
        <LabeledValue label={quote.freight > 0 ? "Total com frete" : "Total"} value={formatMoney(quote.total)} />
        {cheaper && request.lowest_total !== null ? (
          <LabeledValue label="Diferença para o menor preço" value={formatMoney(quote.total - request.lowest_total)} />
        ) : null}
      </LabeledValueList>
      {cheaper ? (
        <>
          <p className="text-sm">{cheaper}</p>
          <FormField
            control={form.control}
            name="reason"
            label="Por que não escolheu o menor preço?"
            optional
            render={({ field, controlProps }) => (
              <Textarea
                {...controlProps}
                {...field}
                rows={2}
                maxLength={TEXT_MAX}
                onKeyDown={(event) => {
                  if (event.key === "Enter") event.stopPropagation();
                }}
              />
            )}
          />
        </>
      ) : null}
      <p className="text-sm text-muted-foreground">Escolher não compra nada. Dá para mudar até a compra.</p>
      <ChangedAlert changes={changes} />
      <StaleAlert message={stale.message} onRefresh={() => onRefresh(stale.isConflict)} />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} disabled={form.formState.isSubmitting} className="max-sm:h-11">
          {BACK_LABEL}
        </Button>
        <SubmitButton pendingLabel="Escolhendo…" className="max-sm:h-11">
          Escolher esta
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function MarkDialog({
  request: live,
  quote: liveQuote,
  open,
  onOpenChange,
  onDone,
  onRefresh,
  onCloseAutoFocus,
}: {
  request: PurchaseRequest;
  quote: Quote | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: (saved: PurchaseRequest) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const { request, quote, changes, keepWithNext } = useFrozenRequest(live, liveQuote, open);
  const close = () => onOpenChange(false);
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-lg"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={(event: FormEvent) => event.stopPropagation()}
      >
        <DialogHeader>
          <DialogTitle>{quote ? `Escolher ${quote.store_name}?` : ""}</DialogTitle>
          <DialogDescription>{requestSummary(request)}</DialogDescription>
        </DialogHeader>
        {open && quote ? (
          <MarkForm
            request={request}
            quote={quote}
            changes={changes}
            onDone={onDone}
            onClose={close}
            onRefresh={(keep) => {
              if (keep) keepWithNext();
              else close();
              onRefresh();
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
