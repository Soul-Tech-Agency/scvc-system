"use client";

import { useId, useState } from "react";

import { CANCEL_LABEL, ConfirmDialog } from "@/components/shared/confirm-dialog";
import { ErrorAlert } from "@/components/shared/error-state";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { Label } from "@/components/ui/label";
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "@/components/ui/select";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";

import { useLinkPurchaseTicket, usePurchaseTickets } from "../api/split-api";
import type { PurchaseTicketOption } from "../api/types";
import { scText } from "../lib/split-lines";

export const LINK_TEXTS = {
  title: "Ligar a compra a um ticket",
  ticket: "Ticket",
  submit: "Ligar ao ticket",
  pending: "Ligando…",
  required: "Escolha o ticket.",
  smaller: "Peso livre menor que a compra.",
  seeTickets: "Ver os tickets",
  refresh: "Atualizar",
  unlinkConfirm: "Desligar",
  unlinked: "Compra desligada do ticket.",
};

export type LinkablePurchase = {
  id: string;
  quantity: number;
  purchased_on: string;
  producer_id: string;
  producer_name: string | null;
  product_id: string;
  product_name: string | null;
  harvest_id: string | null;
  harvest_name: string | null;
  ticket_scale_code: string | null;
};

export function ticketOptionText(option: PurchaseTicketOption): string {
  return `Ticket ${option.scale_code} · ${formatCalendarDate(option.second_weighing_at.slice(0, 10))} · livre ${scText(option.free_quantity)}`;
}

export function linkHelpText(purchase: LinkablePurchase): string {
  return `Só aparecem entradas lançadas no estoque de ${purchase.producer_name ?? ""}, de ${[purchase.product_name, purchase.harvest_name].filter(Boolean).join(" ")}, com peso livre.`;
}

export function afterLinkText(grams: number): string {
  return `Depois de ligar: ${scText(grams)} livres no ticket.`;
}

export function noTicketsText(producer: string): string {
  return `Nenhum ticket de entrada de ${producer} com peso livre nesta safra.`;
}

export function linkedToast(code: string): string {
  return `Compra ligada ao ticket ${code}.`;
}

export function unlinkTitle(code: string): string {
  return `Desligar a compra do ticket ${code}?`;
}

export function unlinkText(grams: number): string {
  return `A compra continua valendo, com o mesmo preço e a mesma conta a pagar. Ela só deixa de aparecer entre as compras do ticket, e os ${scText(grams)} voltam a ficar livres nele.`;
}

function purchaseLine(purchase: LinkablePurchase): string {
  return [`Compra de ${purchase.product_name ?? ""}`.trim(), purchase.producer_name, scText(purchase.quantity), formatCalendarDate(purchase.purchased_on)]
    .filter(Boolean)
    .join(" · ");
}

function LinkForm({ purchase, onDone, onCancel }: { purchase: LinkablePurchase; onDone: () => void; onCancel: () => void }) {
  const id = useId();
  const helpId = useId();
  const errorId = useId();
  const canSeeTickets = useCan("ticket:read");
  const tickets = usePurchaseTickets({
    producer_id: purchase.producer_id,
    product_id: purchase.product_id,
    ...(purchase.harvest_id ? { harvest_id: purchase.harvest_id } : {}),
  });
  const link = useLinkPurchaseTicket(purchase.id);
  const options = tickets.data ?? [];
  const usable = options.filter((option) => option.free_quantity >= purchase.quantity);
  const [chosen, setChosen] = useState<string | null>(null);
  const [missing, setMissing] = useState(false);
  const [failure, setFailure] = useState<{ message: string; refresh: boolean } | null>(null);
  const selected = chosen ?? (usable.length === 1 ? usable[0].ticket_id : null);
  const option = options.find((each) => each.ticket_id === selected) ?? null;

  const submit = async () => {
    if (!selected || !option) {
      setMissing(true);
      return;
    }
    setFailure(null);
    try {
      await link.mutateAsync({ ticket_id: selected });
    } catch (error) {
      const refresh = isApiError(error) && (error.status === 404 || error.status === 409 || error.code === "purchase_already_linked");
      setFailure({ message: errorMessage(error), refresh });
      return;
    }
    notify.success(linkedToast(option.scale_code));
    onDone();
  };

  if (tickets.isPending) {
    return (
      <div className="flex flex-col gap-2" aria-hidden="true">
        <Skeleton className="h-11 w-full" />
      </div>
    );
  }
  if (tickets.isError) return <ErrorAlert message={errorMessage(tickets.error)} onRetry={() => void tickets.refetch()} />;

  return (
    <div className="flex flex-col gap-4">
      {failure ? (
        <Alert variant="destructive" role="alert">
          <AlertDescription className="flex flex-col items-start gap-2">
            <p>{failure.message}</p>
            {failure.refresh ? (
              <Button type="button" variant="outline" className="text-foreground" onClick={onDone}>
                {LINK_TEXTS.refresh}
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {options.length === 0 ? (
        <div className="flex flex-col items-start gap-2">
          <p className="text-sm text-muted-foreground">{noTicketsText(purchase.producer_name ?? "")}</p>
          {canSeeTickets ? <TextLink href="/balanca/tickets">{LINK_TEXTS.seeTickets}</TextLink> : null}
        </div>
      ) : (
        <div className="flex flex-col gap-2">
          <Label htmlFor={id}>{LINK_TEXTS.ticket}</Label>
          <Select
            value={selected ?? ""}
            onValueChange={(next) => {
              setChosen(next);
              setMissing(false);
            }}
          >
            <SelectTrigger
              id={id}
              className="w-full"
              aria-invalid={missing || undefined}
              aria-describedby={[helpId, missing ? errorId : null].filter(Boolean).join(" ")}
            >
              <SelectValue placeholder="Escolha o ticket" />
            </SelectTrigger>
            <SelectContent>
              {options.map((each) => {
                const small = each.free_quantity < purchase.quantity;
                return (
                  <SelectItem key={each.ticket_id} value={each.ticket_id} disabled={small}>
                    {small ? `${ticketOptionText(each)} · ${LINK_TEXTS.smaller}` : ticketOptionText(each)}
                  </SelectItem>
                );
              })}
            </SelectContent>
          </Select>
          <p id={helpId} className="text-sm text-muted-foreground">
            {linkHelpText(purchase)}
          </p>
          {missing ? (
            <p id={errorId} className="text-sm text-destructive">
              {LINK_TEXTS.required}
            </p>
          ) : null}
          {option ? <p className="text-sm">{afterLinkText(option.free_quantity - purchase.quantity)}</p> : null}
        </div>
      )}
      <DialogFooter>
        <Button type="button" variant="outline" onClick={onCancel} disabled={link.isPending} className="max-sm:h-11">
          {CANCEL_LABEL}
        </Button>
        <Button type="button" onClick={() => void submit()} disabled={link.isPending || options.length === 0} className="max-sm:h-11">
          {link.isPending ? LINK_TEXTS.pending : LINK_TEXTS.submit}
        </Button>
      </DialogFooter>
    </div>
  );
}

export function LinkTicketDialog({
  open,
  onOpenChange,
  purchase,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  purchase: LinkablePurchase | null;
}) {
  return (
    <Dialog open={open && purchase !== null} onOpenChange={onOpenChange}>
      <DialogContent className="sm:max-w-lg">
        {purchase ? (
          <>
            <DialogHeader>
              <DialogTitle>{LINK_TEXTS.title}</DialogTitle>
              <DialogDescription>{purchaseLine(purchase)}</DialogDescription>
            </DialogHeader>
            <LinkForm purchase={purchase} onDone={() => onOpenChange(false)} onCancel={() => onOpenChange(false)} />
          </>
        ) : null}
      </DialogContent>
    </Dialog>
  );
}

export function UnlinkTicketDialog({
  open,
  onOpenChange,
  purchase,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  purchase: LinkablePurchase | null;
}) {
  const link = useLinkPurchaseTicket(purchase?.id ?? "");
  return (
    <ConfirmDialog
      open={open && purchase !== null}
      onOpenChange={onOpenChange}
      title={unlinkTitle(purchase?.ticket_scale_code ?? "")}
      description={unlinkText(purchase?.quantity ?? 0)}
      confirmLabel={LINK_TEXTS.unlinkConfirm}
      variant="default"
      codes={["ticket_note_basis_conflict", "conflict"]}
      onConfirm={async () => {
        await link.mutateAsync({ ticket_id: null });
        notify.success(LINK_TEXTS.unlinked);
      }}
    />
  );
}
