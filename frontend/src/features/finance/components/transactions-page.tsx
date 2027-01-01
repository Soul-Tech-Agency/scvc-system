"use client";

import { BookText, Undo2 } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useRef, useState, type ReactNode } from "react";

import {
  DataTable,
  createDataTableColumnHelper,
} from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, EmptyValue, Money } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { StatusBadge } from "@/components/shared/status-badge";
import { FilterField } from "@/components/shared/filter-field";
import { openPeriodControl } from "../lib/open-period";
import { Button } from "@/components/ui/button";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { useCompanyWhileOpen } from "@/lib/active-company";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { MINUS_SIGN, formatMoney, isBeyondSafeInteger } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodDateParams, periodLabel, type PeriodValue, todayInBrasilia, usePeriodParams } from "@/lib/period";
import { cn } from "@/lib/utils";

import { payableFrom, useAccount, useAccounts } from "../api/accounts";
import type { TransactionListParams } from "../api/keys";
import { useTransactions, type Transaction } from "../api/transactions";
import { useCards } from "../api/cards";
import { CARD_BILL_TEXTS } from "../lib/card-bill-texts";
import { withCard } from "../lib/card-texts";
import { ADVANCE_TEXTS, advanceOfEntry, entryAdvanceHint } from "../lib/contract-advances";
import { CREDIT_CARDS_OFFERED } from "../lib/credit-cards";
import { CREDIT_RETURN, CUSTOMER_CREDIT_TEXTS } from "../lib/customer-credit-texts";
import {
  DIRECTIONS,
  NOT_APPLICABLE_TEXT,
  REMOVED_ACCOUNT_LABEL,
  REMOVED_CATEGORY_LABEL,
  transactionCountText,
  type Direction,
} from "../lib/labels";
import { useCategoryChipName, usePlantingChipName } from "../lib/filter-names";
import { hiddenChips, phoneChips } from "../lib/phone-chips";
import { isForbidden } from "../lib/page-errors";
import { FINANCE_PATHS, cardBillsPath, contractPath, historyPath, titlePath, transactionEditPath } from "../lib/paths";
import { reversedOnText } from "../lib/reversal-reason";
import { REDO_TEXTS } from "../lib/settlement-redo";
import { useCanAll } from "../lib/use-can-all";
import { usePathname, useSearchParams } from "next/navigation";
import { AccountSelect } from "./account-select";
import { CategorySelect } from "./category-select";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { PayrollLine } from "./payroll-line";
import { PLANTING_TEXTS, PlantingFilter, useShowsPlanting } from "./planting-field";
import { ReverseIntercompanyDialog } from "../shared-accounts/components/reverse-intercompany-dialog";
import {
  intercompanyTransactionOf,
  receivableSettlementHref,
  transactionDescription,
  type RefundRef,
} from "../shared-accounts/intercompany";
import { ReverseIntercompanyRefundDialog } from "../shared-accounts/components/intercompany-refund-dialogs";
import { shortText } from "../lib/text-limits";
import {
  REFUND_TEXTS,
  REVERSE_TEXTS,
  accountCardReverseDescription,
  accountReverseDescription,
  accountReverseTitle,
  paidTo,
  refundOf,
} from "../shared-accounts/texts";
import { RemoveTransactionDialog } from "./remove-transaction-dialog";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";

export const DEFAULT_PERIOD = "mes";

export const TRANSACTIONS_TEXTS = {
  title: "Lançamentos",
  caption: "Lançamentos das contas",
  emptyTitle: "Nenhum lançamento neste período",
  emptyDescription:
    "Cada baixa, transferência e lançamento manual aparece aqui. Escolha um período maior para ver mais.",
  filteredDescription:
    "Nenhum lançamento corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  fromSettlement: "Vem de uma baixa: estorne a baixa na conta.",
  fromSettlementAsk: "Vem de uma baixa: peça a quem pode estornar a baixa.",
  edit: "Editar",
  editFromSettlement: "Vem de uma baixa: peça a quem pode corrigir a baixa.",
  payableSettlement: "Baixa de conta a pagar",
  receivableSettlement: "Baixa de conta a receber",
  customerCredit: " · ficou como crédito do cliente",
  removedAccountInText: "uma conta removida",
  reverse: "Estornar",
  reversedBadge: "Estornado",
};

const REVERSED_AMOUNT = "text-muted-foreground line-through";

const DIRECTION_OPTIONS = [
  { value: "in", label: "Entradas" },
  { value: "out", label: "Saídas" },
] as const;

const transactionFilters = {
  conta: parseAsString,
  sentido: parseAsStringLiteral(DIRECTIONS),
  categoria: parseAsString,
  plantio: parseAsString,
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  conta: string | null;
  sentido: Direction | null;
  categoria: string | null;
  plantio: string | null;
};

function directionOf(transaction: Transaction): Direction {
  return transaction.direction === "in" ? "in" : "out";
}

export function statementHref(accountId: string, period: PeriodValue): string {
  const params = new URLSearchParams({ conta: accountId });
  if (period.preset !== DEFAULT_PERIOD) params.set("periodo", period.preset);
  if (period.preset === "personalizado" && period.from && period.to) {
    params.set("de", period.from);
    params.set("ate", period.to);
  }
  return `${FINANCE_PATHS.transactions}?${params.toString()}`;
}

export function transferText(transaction: Transaction): string {
  const name = transaction.counterpart_account_name ?? TRANSACTIONS_TEXTS.removedAccountInText;
  return directionOf(transaction) === "out"
    ? `Transferência para ${name}`
    : `Transferência de ${name}`;
}

function refundRefOf(transaction: Transaction): RefundRef | null {
  const label = intercompanyTransactionOf(transaction);
  return label?.refund_id
    ? {
        id: label.refund_id,
        paymentId: label.payment_id,
        date: transaction.occurred_on,
        amount: transaction.amount,
        company: label.company_name,
      }
    : null;
}

function OriginLine({
  transaction,
  period,
}: {
  transaction: Transaction;
  period: PeriodValue;
}) {
  const canSeeTitles = useCan("title:read");
  const intercompany = intercompanyTransactionOf(transaction);
  if (intercompany && directionOf(transaction) === "in") return <>{refundOf(intercompany.company_name)}</>;
  if (intercompany) {
    return (
      <>
        {paidTo(intercompany.company_name)}
        {canSeeTitles ? (
          <>
            {" · "}
            <TextLink href={receivableSettlementHref(intercompany.payment_id)}>
              {REVERSE_TEXTS.seeReceivable}
            </TextLink>
          </>
        ) : null}
      </>
    );
  }
  if (transaction.origin === "settlement") {
    const label =
      directionOf(transaction) === "out"
        ? TRANSACTIONS_TEXTS.payableSettlement
        : TRANSACTIONS_TEXTS.receivableSettlement;
    const card = `${transaction.card ? ` · ${withCard(transaction.card.name)}` : ""}${transaction.customer_credit ? TRANSACTIONS_TEXTS.customerCredit : ""}`;
    if (canSeeTitles && transaction.title_id) {
      return (
        <>
          <TextLink href={titlePath(transaction.title_id, directionOf(transaction))}>{label}</TextLink>
          {card}
        </>
      );
    }
    return <>{`${label}${card}`}</>;
  }
  if (transaction.origin === "transfer") {
    const text = transferText(transaction);
    if (transaction.counterpart_account_id && transaction.counterpart_account_name) {
      return (
        <TextLink href={statementHref(transaction.counterpart_account_id, period)}>{text}</TextLink>
      );
    }
    return <>{text}</>;
  }
  if (transaction.origin === "card_bill") return <>{CARD_BILL_TEXTS.payment}</>;
  if (transaction.origin === "card_refund") return <>{CARD_BILL_TEXTS.refund}</>;
  if (transaction.origin === CREDIT_RETURN) return <>{CUSTOMER_CREDIT_TEXTS.returned}</>;
  const planting = transaction.planting_name ? ` · ${transaction.planting_name}` : "";
  return <>{`Manual · ${transaction.category_name ?? REMOVED_CATEGORY_LABEL}${planting}`}</>;
}

function ReversedLine({ transaction }: { transaction: Transaction }) {
  if (!transaction.deleted_at) return null;
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1 pt-1 text-sm">
      <StatusBadge variant="secondary" icon={Undo2} label={TRANSACTIONS_TEXTS.reversedBadge} />
      <span className="whitespace-pre-line text-muted-foreground wrap-anywhere">
        {reversedOnText(transaction.deleted_at, transaction.reversal_reason)}
      </span>
    </span>
  );
}

function Amount({ transaction }: { transaction: Transaction }) {
  return <Money value={transaction.amount} className={cn(transaction.deleted_at && REVERSED_AMOUNT)} />;
}

function AmountIn({ transaction }: { transaction: Transaction }) {
  if (directionOf(transaction) !== "in") return <EmptyValue hiddenText={NOT_APPLICABLE_TEXT} />;
  return <Amount transaction={transaction} />;
}

function AmountOut({ transaction }: { transaction: Transaction }) {
  if (directionOf(transaction) !== "out") return <EmptyValue hiddenText={NOT_APPLICABLE_TEXT} />;
  return <Amount transaction={transaction} />;
}

export function SignedAmount({ transaction }: { transaction: Transaction }) {
  if (isBeyondSafeInteger(transaction.amount)) return <Amount transaction={transaction} />;
  const sign = directionOf(transaction) === "in" ? "+" : MINUS_SIGN;
  return (
    <span className={cn("tabular-nums", transaction.deleted_at && REVERSED_AMOUNT)}>
      {`${sign}${formatMoney(transaction.amount)}`}
    </span>
  );
}

function AccountLine({ accountId }: { accountId: string }) {
  const canReadAccounts = useCan("account:read");
  const account = useAccount(accountId, { enabled: canReadAccounts });
  if (!account.data) return null;
  return (
    <span>
      {`Conta: ${account.data.name} · Saldo atual `}
      <Money value={account.data.balance} />
    </span>
  );
}

function useTransactionActions(selectAccount: (id: string) => void) {
  const canReadCards = useCan("account:read");
  const creditCards = useCards({ enabled: canReadCards && CREDIT_CARDS_OFFERED }).data?.data ?? [];
  const canSeeTitles = useCan("title:read");
  const canSeeContracts = useCan("contract:read");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("transaction:delete");
  const canReverseSettlement = useCanAll("settlement:delete", "title:read");
  const canRedo = useCanAll("settlement:delete", "settlement:create", "account:read");
  const canEditTransactions = useCan("transaction:update");
  const isOwner = useIsOwner();
  const pathname = usePathname();
  const search = useSearchParams().toString();
  const here = `${pathname}${search ? `?${search}` : ""}`;
  return (transaction: Transaction, onRemove: () => void, onReverse: () => void): RowAction[] => {
    if (transaction.payroll_hidden) return [];
    const counterpart = transaction.counterpart_account_id;
    const titleHrefOf = transaction.title_id ? titlePath(transaction.title_id, directionOf(transaction)) : null;
    const fromSettlement = transaction.origin === "settlement";
    const fromCard = transaction.origin === "card_bill" || transaction.origin === "card_refund";
    const fromCredit = transaction.origin === CREDIT_RETURN;
    const cardOf = (accountId: string | null) => creditCards.find((card) => card.credit?.account_id === accountId);
    const isCharge = transaction.origin === "manual" && cardOf(transaction.account_id) !== undefined;
    const billsCard = isCharge || fromCard ? (cardOf(transaction.account_id) ?? cardOf(counterpart)) : undefined;
    const intercompany = intercompanyTransactionOf(transaction);
    const advance = advanceOfEntry(transaction);
    const isLive = !transaction.deleted_at;
    return [
      ...(isLive && !fromSettlement && !fromCard && !fromCredit && !isCharge && !intercompany && canEditTransactions
        ? [{ kind: "link" as const, label: TRANSACTIONS_TEXTS.edit, href: transactionEditPath(transaction.id, here) }]
        : []),
      ...(billsCard && canSeeTitles
        ? [{ kind: "link" as const, label: CARD_BILL_TEXTS.see, href: cardBillsPath(billsCard.id) }]
        : []),
      ...(fromSettlement && titleHrefOf && canSeeTitles
        ? [{ kind: "link" as const, label: "Ver a conta", href: titleHrefOf }]
        : []),
      ...(advance && canSeeContracts
        ? [{ kind: "link" as const, label: ADVANCE_TEXTS.seeContract, href: contractPath(advance.contract_id) }]
        : []),
      ...(fromSettlement && canEditTransactions && !canRedo
        ? [
            {
              kind: "select" as const,
              label: TRANSACTIONS_TEXTS.edit,
              onSelect: () => undefined,
              disabledHint: TRANSACTIONS_TEXTS.editFromSettlement,
            },
          ]
        : []),
      ...(transaction.origin === "settlement" && titleHrefOf && transaction.origin_id && canSeeTitles && canRedo
        ? [
            {
              kind: "link" as const,
              label: REDO_TEXTS.action,
              href: `${titleHrefOf}?baixa=${transaction.origin_id}`,
            },
          ]
        : []),
      ...(transaction.origin === "transfer" && counterpart && transaction.counterpart_account_name
        ? [
            {
              kind: "select" as const,
              label: `Ver o extrato de ${transaction.counterpart_account_name}`,
              onSelect: () => selectAccount(counterpart),
            },
          ]
        : []),
      ...(canSeeHistory
        ? [
            {
              kind: "link" as const,
              label: "Ver histórico",
              href: historyPath("transaction", transaction.id),
            },
          ]
        : []),
      ...(isLive && canDelete && !isCharge
        ? [
            {
              kind: "destructive" as const,
              label: TRANSACTIONS_TEXTS.reverse,
              onSelect: onRemove,
              disabledHint: intercompany
                ? isOwner
                  ? (directionOf(transaction) === "in" ? REFUND_TEXTS : REVERSE_TEXTS).removeHintOwner(intercompany.company_name)
                  : REVERSE_TEXTS.removeHintOthers(intercompany.company_name)
                : fromSettlement
                  ? canReverseSettlement
                    ? TRANSACTIONS_TEXTS.fromSettlement
                    : TRANSACTIONS_TEXTS.fromSettlementAsk
                  : fromCard
                    ? CARD_BILL_TEXTS.changedInBill
                    : fromCredit
                      ? canReverseSettlement
                        ? CUSTOMER_CREDIT_TEXTS.changedInCredit
                        : CUSTOMER_CREDIT_TEXTS.changedInCreditAsk
                      : advance
                        ? entryAdvanceHint(advance)
                        : null,
            },
          ]
        : []),
      ...(intercompany && isOwner && directionOf(transaction) === "out"
        ? [{ kind: "destructive" as const, label: REVERSE_TEXTS.reverseItem, onSelect: onReverse }]
        : []),
      ...(intercompany?.refund_id && isOwner && CREDIT_CARDS_OFFERED
        ? [{ kind: "destructive" as const, label: REFUND_TEXTS.reverse, onSelect: onReverse }]
        : []),
    ];
  };
}

function TransactionsList() {
  const canCreate = useCan("transaction:create");
  const canReadAccounts = useCan("account:read");
  const periodRef = useRef<HTMLDivElement>(null);
  const areaRef = useRef<HTMLDivElement>(null);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys: listedKeys } = useListFilters(transactionFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const withPlanting = useShowsPlanting();
  const [linkedPlanting] = useState(() => filters.plantio !== null);
  const plantingFilter = withPlanting ? filters.plantio : null;
  const activeKeys = listedKeys.filter((key) => key !== "plantio" || plantingFilter !== null);
  const accounts = useAccounts(undefined, { enabled: canReadAccounts });
  const accountCount = accounts.data?.meta.total;
  const params: TransactionListParams = {
    ...pagination.apiParams,
    include_reversed: true,
    ...periodDateParams(period.value, today),
    ...(filters.conta ? { account_id: filters.conta } : {}),
    ...(filters.sentido ? { direction: filters.sentido } : {}),
    ...(filters.categoria ? { category_id: filters.categoria } : {}),
    ...(plantingFilter ? { planting_id: plantingFilter } : {}),
  };
  const transactions = useTransactions(params);
  const categoryChipName = useCategoryChipName(filters.categoria);
  const plantingChipName = usePlantingChipName(plantingFilter);
  const actionsFor = useTransactionActions((conta) => setFilters({ conta }));
  const [removing, setRemoving] = useState<Transaction | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);
  const [reversing, setReversing] = useState<Transaction | null>(null);
  const reversingIn = useCompanyWhileOpen(reversing !== null) ?? undefined;
  const reversingCompany = reversing ? (intercompanyTransactionOf(reversing)?.company_name ?? "") : "";
  const reversingRefund = reversing ? refundRefOf(reversing) : null;
  const creditCards = useCards({ enabled: canReadAccounts && CREDIT_CARDS_OFFERED }).data?.data ?? [];
  const reversingCard = creditCards.find((card) => card.credit?.account_id === reversing?.account_id);
  const [reversed, setReversed] = useState(false);

  if (isForbidden(transactions.error)) return <ForbiddenState />;

  const periodChanged = period.value.preset !== DEFAULT_PERIOD;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const showAccount = !(accountCount === 1 && !filters.conta);
  const withBalance = filters.conta !== null;

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const askRemove = (transaction: Transaction) => {
    setRemoved(false);
    setRemoving(transaction);
    setConfirming(true);
  };

  const menuLabel = (transaction: Transaction) => `Ações do lançamento ${shortText(transaction.description)}`;
  const descriptionOf = (transaction: Transaction) => {
    const text = transactionDescription(
      transaction.description,
      intercompanyTransactionOf(transaction),
      directionOf(transaction),
    );
    const canEdit = actionsFor(transaction, () => undefined, () => undefined).some(
      (action) => action.kind === "link" && action.label === TRANSACTIONS_TEXTS.edit,
    );
    return canEdit ? shortText(text) : text;
  };
  const newHref = filters.conta
    ? `${FINANCE_PATHS.newTransaction}?conta=${filters.conta}`
    : FINANCE_PATHS.newTransaction;

  const helper = createDataTableColumnHelper<Transaction>();
  const columns = helper.columns([
    helper.display({
      id: "date",
      header: "Data",
      meta: { className: "whitespace-normal wrap-anywhere max-lg:max-w-40" },
      cell: (info) => (
        <span className="flex flex-col">
          <DateTime value={info.row.original.occurred_on} format="date" className="whitespace-nowrap" />
          <span className="text-muted-foreground wrap-anywhere lg:hidden">
            {info.row.original.account_name ?? REMOVED_ACCOUNT_LABEL}
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "description",
      header: "Descrição",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          {info.row.original.payroll_hidden ? (
            <PayrollLine text={info.row.original.description} />
          ) : (
            <>
              <span>{descriptionOf(info.row.original)}</span>
              <span className="text-sm text-muted-foreground">
                <OriginLine transaction={info.row.original} period={period.value} />
              </span>
            </>
          )}
          <ReversedLine transaction={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "account",
      header: "Conta",
      meta: { className: "whitespace-normal wrap-anywhere max-lg:hidden" },
      cell: (info) => info.row.original.account_name ?? REMOVED_ACCOUNT_LABEL,
    }),
    helper.display({
      id: "in",
      header: "Entrada",
      meta: { align: "right" },
      cell: (info) => <AmountIn transaction={info.row.original} />,
    }),
    helper.display({
      id: "out",
      header: "Saída",
      meta: { align: "right" },
      cell: (info) => <AmountOut transaction={info.row.original} />,
    }),
    ...(withBalance
      ? [
          helper.display({
            id: "balance",
            header: "Saldo",
            meta: { align: "right" },
            cell: (info) => <Money value={info.row.original.balance_after} />,
          }),
        ]
      : []),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions
          label={menuLabel(info.row.original)}
          actions={actionsFor(info.row.original, () => askRemove(info.row.original), () => setReversing(info.row.original))}
        />
      ),
    }),
  ]);

  const total = transactions.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty description={TRANSACTIONS_TEXTS.filteredDescription} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={BookText}
      title={TRANSACTIONS_TEXTS.emptyTitle}
      description={TRANSACTIONS_TEXTS.emptyDescription}
      action={
        <div className="flex flex-wrap justify-center gap-2">
          <Button type="button" variant="outline" onClick={() => openPeriodControl(periodRef.current, areaRef.current)}>
            Mudar o período
          </Button>
          {canCreate ? <CreateLink href={newHref}>Novo lançamento</CreateLink> : null}
        </div>
      }
    />
  );

  const values: FilterValues = {
    period: period.value,
    conta: filters.conta,
    sentido: filters.sentido,
    categoria: filters.categoria,
    plantio: plantingFilter,
  };

  const apply = ({ period: nextPeriod, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextPeriod !== period.value) period.setValue(nextPeriod);
  };

  const filterChips = [
    ...phoneChips([
      {
        key: "periodo",
        label: "Período",
        value: periodChanged ? periodLabel(period.value, "Período") : null,
        onRemove: () => period.setValue({ preset: DEFAULT_PERIOD, from: null, to: null }),
      },
      {
        key: "sentido",
        label: "Sentido",
        value: DIRECTION_OPTIONS.find((option) => option.value === filters.sentido)?.label ?? null,
        onRemove: () => setFilters({ sentido: null }),
      },
      {
        key: "conta",
        label: "Conta",
        value: filters.conta === null ? null : (accounts.data?.data.find((a) => a.id === filters.conta)?.name ?? filters.conta),
        onRemove: () => setFilters({ conta: null }),
      },
      {
        key: "categoria",
        label: "Categoria",
        value: categoryChipName,
        onRemove: () => setFilters({ categoria: null }),
      },
    ]),
    ...hiddenChips([
      {
        key: "plantio",
        label: PLANTING_TEXTS.label,
        value: linkedPlanting ? null : plantingChipName,
        onRemove: () => setFilters({ plantio: null }),
      },
    ]),
  ];

  const linkChips: FilterChip[] =
    linkedPlanting && plantingFilter
      ? [{ key: "plantio", label: PLANTING_TEXTS.chip, onRemove: () => setFilters({ plantio: null }) }]
      : [];

  const filterArea: ReactNode = (
    <div ref={areaRef}>
      <FilterBar<FilterValues>
        values={values}
        onChange={apply}
        renderFilters={(draft, change) => (
          <>
            <FilterField kind="period">
              <div ref={periodRef}>
                <PeriodFilter value={draft.period} active={draft.period.preset !== DEFAULT_PERIOD} allowAll onChange={(next) => change({ period: next })} />
              </div>
            </FilterField>
            <FilterField kind="select">
              <FilterSelect
                label="Sentido"
                allOptionLabel="Todos"
                options={DIRECTION_OPTIONS}
                value={draft.sentido}
                onChange={(next) =>
                  change({ sentido: DIRECTION_OPTIONS.find((option) => option.value === next)?.value ?? null })
                }
              />
            </FilterField>
            {showAccount ? (
              <FilterField kind="select">
                <AccountSelect variant="filter" value={draft.conta} onChange={(conta) => change({ conta })} />
              </FilterField>
            ) : null}
            <FilterField kind="combobox">
              <CategorySelect
                variant="filter"
                value={draft.categoria}
                onChange={(categoria) => change({ categoria })}
              />
            </FilterField>
          </>
        )}
        renderMore={
          withPlanting
            ? (draft, change) => (
                <FilterField kind="combobox">
                  <PlantingFilter value={draft.plantio} onChange={(plantio) => change({ plantio })} />
                </FilterField>
              )
            : undefined
        }
        moreActiveCount={plantingFilter ? 1 : 0}
        chips={[...linkChips, ...filterChips]}
        filterCount={4 + (withPlanting ? 1 : 0)}
        activeCount={activeKeys.length + (periodChanged ? 1 : 0)}
        isFiltered={isFiltered}
        onClear={clearAll}
      />
    </div>
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={TRANSACTIONS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : transactionCountText(total)} />}
        description={filters.conta ? <AccountLine accountId={filters.conta} /> : undefined}
        links={
          canCreate && (payableFrom(accounts.data).count ?? 0) >= 2
            ? [{ label: "Transferir", href: `${FINANCE_PATHS.newTransaction}?tipo=transferencia` }]
            : []
        }
        primaryAction={canCreate ? <CreateLink href={newHref}>Novo lançamento</CreateLink> : null}
      />
      <div className="mb-4 flex flex-col gap-3">
        {filterArea}
      </div>
      <DataTable<Transaction>
        caption={TRANSACTIONS_TEXTS.caption}
        columns={columns}
        data={transactions.data?.data}
        total={total}
        getRowId={(transaction) => transaction.id}
        isPending={transactions.isPending}
        isFetching={transactions.isFetching}
        error={transactions.error}
        onRetry={() => void transactions.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(transaction) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <span className="min-w-0 pt-2.5 font-medium wrap-anywhere">
                {transaction.payroll_hidden ? (
                  <PayrollLine text={transaction.description} />
                ) : (
                  descriptionOf(transaction)
                )}
              </span>
              <div className="flex shrink-0 items-start gap-1">
                <span className="pt-2.5">
                  <SignedAmount transaction={transaction} />
                </span>
                <RowActions
                  label={menuLabel(transaction)}
                  actions={actionsFor(transaction, () => askRemove(transaction), () => setReversing(transaction))}
                />
              </div>
            </div>
            <span className="text-sm text-muted-foreground">
              <DateTime value={transaction.occurred_on} format="date" />
              {` · ${transaction.account_name ?? REMOVED_ACCOUNT_LABEL}`}
            </span>
            {transaction.payroll_hidden ? null : (
              <span className="text-sm">
                <OriginLine transaction={transaction} period={period.value} />
              </span>
            )}
            <ReversedLine transaction={transaction} />
            {withBalance ? (
              <span className="text-sm">
                {"Saldo "}
                <Money value={transaction.balance_after} />
              </span>
            ) : null}
          </div>
        )}
      />
      <ReverseIntercompanyDialog
        side="account"
        paymentId={reversing ? (intercompanyTransactionOf(reversing)?.payment_id ?? null) : null}
        company={reversingCompany}
        title={accountReverseTitle(reversingCompany)}
        companyId={reversingIn}
        description={
          reversingCard
            ? accountCardReverseDescription(reversingCard.name, reversingCompany)
            : accountReverseDescription(formatMoney(reversing?.amount ?? 0), reversingCompany)
        }
        open={reversing !== null && reversingRefund === null}
        onOpenChange={(open) => {
          if (!open) setReversing(null);
        }}
        onReversed={() => setReversed(true)}
        onRefresh={() => setReversing(null)}
        onCloseAutoFocus={(event) => {
          if (!reversed) return;
          setReversed(false);
          event.preventDefault();
          focusPageHeading();
        }}
      />
      <ReverseIntercompanyRefundDialog
        side="account"
        refund={reversingRefund}
        companyId={reversingIn}
        open={reversingRefund !== null}
        onOpenChange={(open) => {
          if (!open) setReversing(null);
        }}
        onDone={() => setReversed(true)}
        onCloseAutoFocus={(event) => {
          if (!reversed) return;
          setReversed(false);
          event.preventDefault();
          focusPageHeading();
        }}
      />
      <RemoveTransactionDialog
        target={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onGone={() => {
          setConfirming(false);
          void transactions.refetch();
        }}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function TransactionsPage() {
  const canRead = useCan("transaction:read");
  return canRead ? <TransactionsList /> : <ForbiddenState />;
}
