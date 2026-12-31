"use client";

import { TriangleAlert } from "lucide-react";
import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { useCan } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";

import type { Ticket } from "../api/tickets";
import { useChooseWithoutHarvest, type TicketChoice } from "../api/without-harvest";
import { ticketCountText } from "../lib/labels";
import { MANUAL_APPROVAL_OFFERED, isManualTicket } from "../lib/manual-ticket";
import { WITHOUT_HARVEST_ACTIVE } from "../lib/without-harvest";

export const LEAVE_WITHOUT_HARVEST = "Deixar sem safra";
export const UNDO_WITHOUT_HARVEST = "Desfazer “Sem safra”";
export const SELECT_TICKETS_HELP = "Marque os tickets que ficam sem safra.";
export const ASKS_APPROVAL_AGAIN = "Os tickets manuais voltam a esperar a aprovação de um responsável.";
export const NOTHING_TO_CHANGE = "Nenhum dos tickets marcados pode mudar agora.";
const IN_STOCK: readonly Ticket["stock_status"][] = ["requested", "posted", "reversal_requested"];

function codes(tickets: readonly { scale_code: string | null }[]): string {
  return tickets.map((ticket) => ticket.scale_code ?? "ticket removido").join(", ");
}

export function useTicketSelection(rows: readonly Ticket[], offered = WITHOUT_HARVEST_ACTIVE) {
  const canUpdate = useCan("ticket:update");
  const [selected, setSelected] = useState<ReadonlySet<string>>(() => new Set());
  const selectable = rows.filter((ticket) => !ticket.removal);
  return {
    active: offered && canUpdate,
    selectable,
    chosen: selectable.filter((ticket) => selected.has(ticket.id)),
    toggle: (id: string, checked: boolean) =>
      setSelected((current) => {
        const next = new Set(current);
        if (checked) next.add(id);
        else next.delete(id);
        return next;
      }),
    select: (ids: readonly string[]) => setSelected(new Set(ids)),
  };
}

export type TicketSelection = ReturnType<typeof useTicketSelection>;

export function SelectAllTickets({ selection }: { selection: TicketSelection }) {
  const { chosen, selectable, select } = selection;
  const all = selectable.length > 0 && chosen.length === selectable.length;
  return (
    <Checkbox
      aria-label="Marcar todos os tickets desta página"
      checked={all ? true : chosen.length > 0 ? "indeterminate" : false}
      disabled={selectable.length === 0}
      onCheckedChange={() => select(all ? [] : selectable.map((ticket) => ticket.id))}
    />
  );
}

export function SelectTicket({ ticket, selection }: { ticket: Ticket; selection: TicketSelection }) {
  if (ticket.removal) return null;
  return (
    <Checkbox
      aria-label={`Marcar o ticket ${ticket.scale_code}`}
      checked={selection.chosen.some((chosen) => chosen.id === ticket.id)}
      onCheckedChange={(checked) => selection.toggle(ticket.id, checked === true)}
      className="max-md:size-6 max-md:after:-inset-y-3"
    />
  );
}

export function WithoutHarvestBar({ selection }: { selection: TicketSelection }) {
  const choose = useChooseWithoutHarvest();
  const bar = useRef<HTMLElement>(null);
  const saved = useRef(false);
  const [leaving, setLeaving] = useState(true);
  const [open, setOpen] = useState(false);
  const [asked, setAsked] = useState<readonly Ticket[]>([]);
  const [refused, setRefused] = useState<TicketChoice[]>([]);
  if (!selection.active) return null;

  const { chosen } = selection;
  const inStock = asked.filter((ticket) => IN_STOCK.includes(ticket.stock_status));
  const changing = asked.filter(
    (ticket) => !IN_STOCK.includes(ticket.stock_status) && Boolean(ticket.without_harvest) !== leaving,
  );
  const ask = (next: boolean) => {
    saved.current = false;
    setRefused([]);
    setAsked(chosen);
    setLeaving(next);
    setOpen(true);
  };
  const confirm = async () => {
    const choices = await choose.mutateAsync({
      ticket_ids: changing.map((ticket) => ticket.id),
      without_harvest: leaving,
    });
    const failed = choices
      .filter((choice) => !choice.ok)
      .map((choice) =>
        choice.code === "internal"
          ? { ...choice, scale_code: changing.find((ticket) => ticket.id === choice.ticket_id)?.scale_code ?? null }
          : choice,
      );
    const done = choices.length - failed.length;
    saved.current = true;
    setRefused(failed);
    selection.select(failed.map((choice) => choice.ticket_id));
    if (done > 0) {
      notify.success(
        leaving ? `${ticketCountText(done)} sem safra.` : `${ticketCountText(done)} com a safra escolhida pelo estoque.`,
      );
    }
  };

  return (
    <section
      ref={bar}
      tabIndex={-1}
      aria-label="Tickets marcados"
      className="mb-4 flex flex-col gap-3 outline-none focus-visible:ring-2 focus-visible:ring-ring"
    >
      <div className="flex flex-wrap items-center gap-2">
        <p role="status" className="text-sm text-muted-foreground">
          {chosen.length === 0
            ? SELECT_TICKETS_HELP
            : `${ticketCountText(chosen.length)} ${chosen.length === 1 ? "marcado" : "marcados"}`}
        </p>
        <Button type="button" variant="outline" disabled={chosen.length === 0} onClick={() => ask(true)}>
          {LEAVE_WITHOUT_HARVEST}
        </Button>
        {chosen.some((ticket) => ticket.without_harvest) ? (
          <Button type="button" variant="outline" onClick={() => ask(false)}>
            {UNDO_WITHOUT_HARVEST}
          </Button>
        ) : null}
      </div>
      {refused.length > 0 ? (
        <Alert variant="warning" role="alert">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>
            <p>{refused.length === 1 ? "1 ticket não mudou:" : `${refused.length} tickets não mudaram:`}</p>
            <ul className="list-disc pl-4">
              {refused.map((choice) => (
                <li key={choice.ticket_id}>{`${codes([choice])}: ${choice.message ?? ""}`}</li>
              ))}
            </ul>
          </AlertDescription>
        </Alert>
      ) : null}
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        variant="default"
        title={
          leaving
            ? `Deixar ${ticketCountText(changing.length)} sem safra?`
            : `Desfazer “Sem safra” em ${ticketCountText(changing.length)}?`
        }
        description={
          changing.length === 0
            ? NOTHING_TO_CHANGE
            : leaving
              ? "Quando for lançado, o grão entra ou sai do estoque sem safra. O ticket recusado ou desfeito só volta ao estoque quando você relançar."
              : "O estoque volta a escolher a safra quando o ticket for lançado."
        }
        notice={
          <>
            {MANUAL_APPROVAL_OFFERED && changing.some(isManualTicket) ? (
              <p className="text-sm">{ASKS_APPROVAL_AGAIN}</p>
            ) : null}
            {inStock.length > 0 ? (
              <p className="text-sm wrap-anywhere">
                {`Ficam como estão, porque já foram para o estoque: ${codes(inStock)}. Para mudar, desfaça o lançamento antes.`}
              </p>
            ) : null}
          </>
        }
        confirmLabel={leaving ? LEAVE_WITHOUT_HARVEST : UNDO_WITHOUT_HARVEST}
        pendingLabel="Salvando…"
        confirmDisabled={changing.length === 0}
        onConfirm={confirm}
        onCloseAutoFocus={(event) => {
          if (!saved.current) return;
          event.preventDefault();
          bar.current?.focus();
        }}
      />
    </section>
  );
}
