"use client";

import type { Dispatch, SetStateAction } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { notify } from "@/lib/notify";

import {
  useApplyMarkToReceived,
  useReadReceivedTickets,
  useReceivedTickets,
  type DiscountAlias,
  type ReceivedTickets,
} from "../api/aliases";
import { codeName, receivedTicketsText } from "../lib/labels";

const APPLY_LABEL = "Valer para os já recebidos";

export type ReceivedQuestion = { alias: DiscountAlias; count: ReceivedTickets; open: boolean };

export function ReceivedTicketsButton({
  alias,
  pending,
  onAsk,
}: {
  alias: DiscountAlias;
  pending: boolean;
  onAsk: (alias: DiscountAlias, count: ReceivedTickets) => void;
}) {
  const { data: count } = useReceivedTickets(alias, alias.moisture && !pending);
  if (pending || !count?.tickets) return null;
  return (
    <Button
      type="button"
      variant="outline"
      className="max-md:w-full"
      aria-label={`${APPLY_LABEL}: ${codeName(alias.name, alias.external_id)} (código ${alias.external_id})`}
      onClick={() => onAsk(alias, count)}
    >
      {APPLY_LABEL}
    </Button>
  );
}

export function ReceivedTicketsDialog({
  question,
  onChange,
}: {
  question: ReceivedQuestion;
  onChange: Dispatch<SetStateAction<ReceivedQuestion | null>>;
}) {
  const { alias, count, open } = question;
  const apply = useApplyMarkToReceived();
  const read = useReadReceivedTickets();
  const name = codeName(alias.name, alias.external_id);
  const change = (part: Partial<ReceivedQuestion>) =>
    onChange((current) => (current?.alias === alias ? { ...current, ...part } : current));
  return (
    <ConfirmDialog
      open={open}
      onOpenChange={(next) => change({ open: next })}
      variant="default"
      title={
        alias.moisture
          ? `Marcar «${name}» como umidade também nos tickets já recebidos?`
          : `Desmarcar «${name}» também nos tickets já recebidos?`
      }
      description={receivedTicketsText(count)}
      cancelLabel="Só os próximos"
      confirmLabel={APPLY_LABEL}
      pendingLabel="Mudando…"
      codes={["received_tickets_changed"]}
      onConfirm={async () => {
        if (count.tickets === 0) return;
        await apply.mutateAsync({ alias, count });
        notify.success("A mudança vale também para os tickets já recebidos.");
      }}
      onError={() => {
        read(alias).then(
          (fresh) => change({ count: fresh }),
          () => undefined,
        );
      }}
    />
  );
}
