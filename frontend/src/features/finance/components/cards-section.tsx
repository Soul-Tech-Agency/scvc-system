"use client";

import { useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyValue, Money } from "@/components/shared/formatted-values";
import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { cn } from "@/lib/utils";

import { printedTotal } from "../api/card-bills";
import { useCards, type Card, type CreditCard } from "../api/cards";
import { CARD_TEXTS, cardNumberText, debitedFrom, dueOnText } from "../lib/card-texts";
import { CARD_BILL_TEXTS } from "../lib/card-bill-texts";
import { cardBillPath, cardBillsPath, cardPath, historyPath } from "../lib/paths";
import { RemoveCardDialog } from "./remove-card-dialog";
import { RowActions, type RowAction } from "./row-actions";

function isCreditCard(card: Card): card is CreditCard {
  return card.credit !== null;
}

function useCardActions() {
  const canUpdate = useCan("account:update");
  const canSeeHistory = useCan("change_record:read");
  const canReadBills = useCan("title:read");
  const canDelete = useCan("account:delete");
  return (card: Card, onRemove: () => void): RowAction[] => [
    ...(canReadBills && card.credit
      ? [{ kind: "link" as const, label: CARD_BILL_TEXTS.see, href: cardBillsPath(card.id) }]
      : []),
    { kind: "link", label: canUpdate ? "Editar" : "Ver", href: cardPath(card.id) },
    ...(canSeeHistory
      ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("card", card.id) }]
      : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: onRemove }] : []),
  ];
}

function CurrentBill({ card }: { card: CreditCard }) {
  const canReadBills = useCan("title:read");
  const bill = card.credit.current_bill;
  if (!bill) return <EmptyValue />;
  return (
    <span className="flex flex-col">
      <Money value={printedTotal(bill)} />
      <span className="text-sm text-muted-foreground tabular-nums">
        {canReadBills ? (
          <TextLink href={cardBillPath(bill.id)}>{dueOnText(bill.due_on)}</TextLink>
        ) : (
          dueOnText(bill.due_on)
        )}
      </span>
    </span>
  );
}

function Available({ value }: { value: number | null }) {
  if (value === null) return <EmptyValue />;
  return (
    <span className={cn(value < 0 && "text-destructive")}>
      <Money value={value} />
    </span>
  );
}

function CreditCardsTable({ cards, actions }: { cards: CreditCard[]; actions: (card: Card) => ReactNode }) {
  const helper = createDataTableColumnHelper<CreditCard>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: CARD_TEXTS.single,
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          <TextLink href={cardPath(info.row.original.id)}>{info.row.original.name}</TextLink>
          <span className="text-sm text-muted-foreground tabular-nums">{cardNumberText(info.row.original)}</span>
        </span>
      ),
    }),
    helper.display({
      id: "bill",
      header: CARD_TEXTS.currentBill,
      meta: { align: "right" },
      cell: (info) => <CurrentBill card={info.row.original} />,
    }),
    helper.display({
      id: "owed",
      header: CARD_TEXTS.owed,
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.credit.owed} />,
    }),
    helper.display({
      id: "available",
      header: CARD_TEXTS.available,
      meta: { align: "right" },
      cell: (info) => <Available value={info.row.original.credit.available} />,
    }),
    helper.display({
      id: "credit",
      header: CARD_TEXTS.creditLeft,
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.credit.credit} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => actions(info.row.original),
    }),
  ]);
  return (
    <DataTable<CreditCard>
      caption={CARD_TEXTS.creditCaption}
      columns={columns}
      data={cards}
      getRowId={(card) => card.id}
      isPending={false}
      empty={null}
      mobileRow={(card) => (
        <div className="flex items-start justify-between gap-3">
          <div className="flex min-w-0 flex-1 flex-col gap-2">
            <div className="flex flex-col gap-1">
              <TextLink href={cardPath(card.id)} className="wrap-anywhere">
                {card.name}
              </TextLink>
              <span className="text-sm text-muted-foreground tabular-nums">{cardNumberText(card)}</span>
            </div>
            <dl className="grid grid-cols-[1fr_auto] gap-x-3 gap-y-1 text-sm *:even:text-right">
              <dt className="text-muted-foreground">{CARD_TEXTS.currentBill}</dt>
              <dd>
                <CurrentBill card={card} />
              </dd>
              <dt className="text-muted-foreground">{CARD_TEXTS.owed}</dt>
              <dd>
                <Money value={card.credit.owed} />
              </dd>
              {card.credit.available === null ? null : (
                <>
                  <dt className="text-muted-foreground">{CARD_TEXTS.available}</dt>
                  <dd>
                    <Available value={card.credit.available} />
                  </dd>
                </>
              )}
              {card.credit.credit === 0 ? null : (
                <>
                  <dt className="text-muted-foreground">{CARD_TEXTS.creditLeft}</dt>
                  <dd>
                    <Money value={card.credit.credit} />
                  </dd>
                </>
              )}
            </dl>
          </div>
          {actions(card)}
        </div>
      )}
    />
  );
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

  const all = cards.data?.data ?? [];
  const rows = all.filter((card) => card.credit === null);
  const creditCards = all.filter(isCreditCard);
  const shown = rows.length > 0 || cards.isError;

  return (
    <>
      {creditCards.length > 0 ? (
        <section aria-labelledby="credit-cards-heading" className="flex flex-col gap-3 pt-8">
          <h2 id="credit-cards-heading" className="text-lg font-semibold">
            {CARD_TEXTS.creditSection}
          </h2>
          <CreditCardsTable cards={creditCards} actions={actions} />
        </section>
      ) : null}
      {shown ? (
        <section aria-labelledby="cards-heading" className="flex flex-col gap-3 pt-8">
          <h2 id="cards-heading" className="text-lg font-semibold">
            {creditCards.length > 0 ? CARD_TEXTS.debitSection : CARD_TEXTS.section}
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
