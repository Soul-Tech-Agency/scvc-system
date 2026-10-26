"use client";

import { zodResolver } from "@hookform/resolvers/zod";
import { useEffect, type FormEvent } from "react";
import { useForm } from "react-hook-form";
import { z } from "zod";

import { Form } from "@/components/shared/form";
import { FormField } from "@/components/shared/form-field";
import { SubmitButton } from "@/components/shared/submit-button";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { Textarea } from "@/components/ui/textarea";
import { useMe } from "@/lib/account/queries";
import type { ApiErrorOptions } from "@/lib/form-errors";
import { formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useDecide, type PurchaseRequest } from "../api/purchase-requests";
import { cheapestQuotes, joinNames, requestSummary, TEXT_MAX } from "../lib/labels";
import { optionalText } from "../schemas/procurement-schemas";
import { BACK_LABEL, StaleAlert, useStaleError } from "./stale-alert";

const noteSchema = z.object({ note: optionalText });
type NoteInput = z.input<typeof noteSchema>;
type NoteValues = z.output<typeof noteSchema>;

const API_ERRORS: ApiErrorOptions<NoteInput> = { fallback: "toast" };

export function noticeTarget(request: PurchaseRequest, meId: string | undefined): string | null {
  const choice = request.choice;
  if (!choice?.chosen_by_name || !choice.chosen_by || choice.chosen_by === meId) return null;
  return choice.chosen_by_name;
}

export function comparisonLine(request: PurchaseRequest): string | null {
  const choice = request.choice;
  const quotes = request.quotes ?? [];
  if (!choice) return null;
  if (choice.quote_id === null) return "Compra sem cotação: não há outras lojas para comparar.";
  if (quotes.length < 2) return null;
  if (choice.lowest) return "É a loja de menor preço.";
  const cheapest = cheapestQuotes(quotes);
  const total = request.lowest_total ?? cheapest[0]?.total ?? 0;
  if (cheapest.length > 1) {
    return `As de menor preço são a ${joinNames(cheapest.map((quote) => quote.store_name))} (${formatMoney(total)}).`;
  }
  return `${formatMoney(choice.amount - total)} a mais que a ${cheapest[0]?.store_name ?? ""}, a de menor preço (${formatMoney(total)}).`;
}

function ApprovalForm({
  request,
  approve,
  onDone,
  onClose,
  onRefresh,
}: {
  request: PurchaseRequest;
  approve: boolean;
  onDone: (saved: PurchaseRequest) => void;
  onClose: () => void;
  onRefresh: () => void;
}) {
  const decide = useDecide(request.id);
  const stale = useStaleError({ notFoundToast: true, onNotFound: onRefresh });
  const target = noticeTarget(request, useMe().data?.id);
  const choice = request.choice;
  const form = useForm<NoteInput, unknown, NoteValues>({
    resolver: zodResolver(noteSchema),
    mode: "onTouched",
    defaultValues: { note: "" },
  });

  useEffect(() => {
    form.setFocus("note");
  }, [form]);

  const onSubmit = async ({ note }: NoteValues) => {
    await stale.run(async () => {
      const saved = await decide.mutateAsync({
        approve,
        body: { ...(note ? { note } : {}), version: request.version },
      });
      notify.success(
        [approve ? "Compra aprovada." : "Compra não aprovada.", target ? `${target} vai receber um aviso.` : null]
          .filter(Boolean)
          .join(" "),
      );
      onDone(saved);
    });
  };

  const consequence = approve
    ? "Depois de aprovado, o comprador pode marcar a compra nesta loja."
    : "O pedido volta para o comprador, que pode escolher outra loja.";
  const comparison = comparisonLine(request);

  return (
    <Form form={form} onSubmit={onSubmit} apiErrors={API_ERRORS} warnOnLeave={false} className="gap-4">
      {choice ? (
        <div className="flex flex-col gap-1 text-sm">
          <p className="flex justify-between gap-3 font-medium">
            <span className="wrap-anywhere">{choice.store_name}</span>
            <span className="tabular-nums">{formatMoney(choice.amount)}</span>
          </p>
          {comparison ? <p className="text-muted-foreground">{comparison}</p> : null}
          {choice.chosen_by_name || choice.reason ? (
            <p className="text-muted-foreground">
              {[
                choice.chosen_by_name ? `Escolhida por ${choice.chosen_by_name}.` : null,
                choice.reason ? `Motivo: ${choice.reason}` : null,
              ]
                .filter(Boolean)
                .join(" ")}
            </p>
          ) : null}
        </div>
      ) : null}
      <FormField
        control={form.control}
        name="note"
        label="Observação"
        optional
        description={approve ? undefined : "Diga ao comprador o que fazer. Exemplo: Compre na Loja B."}
        render={({ field, controlProps }) => (
          <Textarea {...controlProps} {...field} rows={2} maxLength={TEXT_MAX} />
        )}
      />
      <p className="text-sm text-muted-foreground">
        {[consequence, target ? `${target} vai receber um aviso.` : null].filter(Boolean).join(" ")}
      </p>
      <StaleAlert message={stale.message} onRefresh={onRefresh} />
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onClose} disabled={form.formState.isSubmitting} className="max-sm:h-11">
          {BACK_LABEL}
        </Button>
        <SubmitButton pendingLabel={approve ? "Aprovando…" : "Registrando…"} className="max-sm:h-11">
          {approve ? "Aprovar" : "Não aprovar"}
        </SubmitButton>
      </DialogFooter>
    </Form>
  );
}

export function ApprovalDialog({
  request,
  approve,
  open,
  onOpenChange,
  onDone,
  onRefresh,
  onCloseAutoFocus,
}: {
  request: PurchaseRequest | null;
  approve: boolean;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onDone?: (saved: PurchaseRequest) => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const returnFocus = useReturnFocus(onCloseAutoFocus);
  const close = () => onOpenChange(false);
  const store = request?.choice?.store_name ?? "";
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        className="sm:max-w-md"
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
        onSubmit={(event: FormEvent) => event.stopPropagation()}
      >
        <DialogHeader>
          <DialogTitle>{approve ? `Aprovar a compra na ${store}?` : `Não aprovar a compra na ${store}?`}</DialogTitle>
          <DialogDescription>{request ? requestSummary(request) : ""}</DialogDescription>
        </DialogHeader>
        {open && request ? (
          <ApprovalForm
            request={request}
            approve={approve}
            onClose={close}
            onRefresh={() => {
              close();
              onRefresh();
            }}
            onDone={(saved) => {
              close();
              onDone?.(saved);
            }}
          />
        ) : null}
      </DialogContent>
    </Dialog>
  );
}
