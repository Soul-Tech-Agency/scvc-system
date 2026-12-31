"use client";

import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { isLostAnswer } from "@/lib/api/register-key";
import { formatCount } from "@/lib/formatters";

import type { useRepostLoad } from "../api/refused-tickets";
import type { Ticket } from "../api/tickets";
import { answerOf } from "../lib/refused-loads";
import { takesOwnGrain } from "../lib/ticket-view";
import type { TicketSelection } from "./without-harvest";

type Result = { id: string; text: string; entered: boolean };

function loads(count: number): string {
  return count === 1 ? "1 carga" : `${formatCount(count)} cargas`;
}

export function RepostManyBar({
  selection,
  post,
  follow,
}: { selection: TicketSelection } & Pick<ReturnType<typeof useRepostLoad>, "post" | "follow">) {
  const bar = useRef<HTMLElement>(null);
  const sent = useRef(false);
  const [open, setOpen] = useState(false);
  const [asked, setAsked] = useState<readonly Ticket[]>([]);
  const [step, setStep] = useState(0);
  const [results, setResults] = useState<readonly Result[]>([]);
  if (!selection.active) return null;

  const { chosen, selectable, select } = selection;
  if (selectable.length === 0 && results.length === 0 && !open) return null;
  const all = selectable.length > 0 && chosen.length === selectable.length;
  const marked = chosen.length === 1 ? "marcada" : "marcadas";
  const progress = `Enviando ${step} de ${asked.length}…`;

  const ask = () => {
    sent.current = false;
    setStep(0);
    setResults([]);
    setAsked(chosen);
    setOpen(true);
  };

  const sendAll = async () => {
    const told: Result[] = [];
    let connected = true;
    for (const { id, scale_code: code } of [...asked].reverse()) {
      if (!connected) {
        told.push({ id, text: `Ticket ${code} não foi enviado.`, entered: false });
        continue;
      }
      setStep((current) => current + 1);
      try {
        const ticket = await post(id);
        const answer = ticket.stock_status === "requested" ? await follow(ticket) : ticket;
        if (answer === undefined) return;
        told.push({ id, text: answerOf(code, answer).text, entered: answer?.stock_status === "posted" });
      } catch (error) {
        connected = !isLostAnswer(error) && !isHandledByTheShell(error);
        told.push({ id, text: `Ticket ${code}: ${errorMessage(error)}`, entered: false });
      }
    }
    sent.current = true;
    setResults(told);
    select(told.filter((result) => !result.entered).map((result) => result.id));
  };

  return (
    <section
      ref={bar}
      tabIndex={-1}
      aria-label="Cargas marcadas"
      className="mb-4 flex flex-col gap-3 outline-none focus-visible:ring-2 focus-visible:ring-ring"
    >
      <div className="flex flex-wrap items-center gap-2">
        <p role="status" className="text-sm text-muted-foreground max-md:w-full">
          {chosen.length === 0 ? "Marque as cargas que quer relançar." : `${loads(chosen.length)} ${marked}`}
        </p>
        <Button
          type="button"
          variant="outline"
          className="max-md:w-full"
          disabled={selectable.length === 0}
          onClick={() => select(all ? [] : selectable.map((ticket) => ticket.id))}
        >
          {all ? "Desmarcar todas" : "Marcar todas"}
        </Button>
        <Button type="button" className="max-md:w-full" disabled={chosen.length === 0} onClick={ask}>
          {chosen.length === 0 ? "Relançar marcadas" : `Relançar ${formatCount(chosen.length)} ${marked}`}
        </Button>
      </div>
      <div role="status" className="text-sm empty:hidden">
        {results.length > 0 ? (
          <ul className="list-disc pl-4">
            {results.map((result) => (
              <li key={result.id} className="wrap-anywhere">
                {result.text}
              </li>
            ))}
          </ul>
        ) : null}
      </div>
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        variant="default"
        title={`Relançar ${loads(asked.length)}?`}
        description="Vão uma de cada vez, da mais antiga à mais nova. Uma recusa não impede as outras."
        notice={
          <div className="flex flex-col gap-2 text-sm">
            {asked.some(takesOwnGrain) ? (
              <>
                <p>O estoque da companhia pode ficar negativo, e cada saída de grão dele vira venda.</p>
                <p>Confira se nenhuma foi deixada de fora no fechamento da safra.</p>
              </>
            ) : null}
            {asked.some((ticket) => ticket.closed_month) ? (
              <p>As de mês fechado esperam e entram sozinhas quando o mês for reaberto.</p>
            ) : null}
            <p>Alguma já foi lançada à mão no Estoque? Desmarque, senão ela conta duas vezes.</p>
            <p role="status" className="sr-only">
              {step > 0 ? progress : null}
            </p>
          </div>
        }
        confirmLabel="Relançar"
        pendingLabel={progress}
        onConfirm={sendAll}
        onCloseAutoFocus={(event) => {
          if (!sent.current) return;
          event.preventDefault();
          bar.current?.focus();
        }}
      />
    </section>
  );
}
