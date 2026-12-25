"use client";

import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";

import { useCards, type Card } from "../api/cards";
import { CARD_TEXTS, cardNumberText, debitedFrom } from "../lib/card-texts";
import { cardPath, historyPath } from "../lib/paths";
import { RemoveCardDialog } from "./remove-card-dialog";
import { RowActions, type RowAction } from "./row-actions";

function useCardActions() {
  const canUpdate = useCan("account:update");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("account:delete");
  return (card: Card, onRemove: () => void): RowAction[] => [
    { kind: "link", label: canUpdate ? "Editar" : "Ver", href: cardPath(card.id) },
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("card", card.id) }]
      : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: onRemove }] : []),
  ];
}

export function CardsSection() {
  const cards = useCards();
  const actionsFor = useCardActions();
  const [removing, setRemoving] = useState<Card | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  const askRemove = (card: Card) => {
    setRemoved(false);
    setRemoving(card);
    setConfirming(true);
  };

  const actions = (card: Card) => (
    <RowActions label={`Ações do cartão ${card.name}`} actions={actionsFor(card, () => askRemove(card))} />
  );

  const helper = createDataTableColumnHelper<Card>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: CARD_TEXTS.single,
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => <TextLink href={cardPath(info.row.original.id)}>{info.row.original.name}</TextLink>,
    }),
    helper.display({
      id: "kind",
      header: "Tipo",
      cell: () => CARD_TEXTS.debit,
    }),
    helper.display({
      id: "number",
      header: CARD_TEXTS.brand,
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => <span className="tabular-nums">{cardNumberText(info.row.original)}</span>,
    }),
    helper.display({
      id: "account",
      header: "Conta",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => debitedFrom(info.row.original.bank_account_name),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => actions(info.row.original),
    }),
  ]);

  const rows = cards.data?.data ?? [];
  const shown = rows.length > 0 || cards.isError;

  return (
    <>
      {shown ? (
        <section aria-labelledby="cards-heading" className="flex flex-col gap-3 pt-8">
          <h2 id="cards-heading" className="text-lg font-semibold">
            {CARD_TEXTS.section}
          </h2>
          <DataTable<Card>
            caption={CARD_TEXTS.caption}
            columns={columns}
            data={rows}
            getRowId={(card) => card.id}
            isPending={false}
            isFetching={cards.isFetching}
            error={cards.error}
            onRetry={() => void cards.refetch()}
            empty={null}
            mobileRow={(card) => (
              <div className="flex items-start justify-between gap-3">
                <div className="flex min-w-0 flex-col gap-1">
                  <TextLink href={cardPath(card.id)} className="wrap-anywhere">
                    {card.name}
                  </TextLink>
                  <span className="text-sm">{debitedFrom(card.bank_account_name)}</span>
                  <span className="text-sm text-muted-foreground tabular-nums">
                    {`${CARD_TEXTS.debit} · ${cardNumberText(card)}`}
                  </span>
                </div>
                {actions(card)}
              </div>
            )}
          />
        </section>
      ) : null}
      <RemoveCardDialog
        target={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onGone={() => {
          setConfirming(false);
          void cards.refetch();
        }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </>
  );
}
