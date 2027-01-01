"use client";

import { HandCoins, TriangleAlert } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryState } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { LoadingState } from "@/components/shared/loading-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { usePageError } from "@/lib/page-hold";
import { useReturnFocus } from "@/lib/use-return-focus";

import { useBrokerDebit, useBrokerDebits, type BrokerDebit } from "../api/broker-debits";
import {
  BROKER_DEBIT_FILTERS,
  BROKER_DEBIT_TEXTS,
  brokerDebitCountText,
  brokerOf,
  changeText,
  declinedText,
  eventAmountText,
  eventPerson,
  eventText,
  isToCheck,
  undoneText,
} from "../lib/broker-debits";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { MISSING_PARTNER_LABEL, useMissingPartner } from "../lib/missing-records";
import { isForbidden } from "../lib/page-errors";
import { COMMISSIONS_PATH, salePath, titleHref } from "../lib/paths";
import { useCanAll } from "../lib/use-can-all";
import { BrokerDebitDialog, type BrokerDebitDecision } from "./broker-debit-dialog";
import { COMMISSIONS_TEXTS, ContractLine } from "./commissions-page";
import { BrokerDebitStatusBadge } from "./finance-badges";
import { PartnerValue, SackQuantity } from "./operation-parts";

const debitFilters = {
  corretor: parseAsString,
  situacao: parseAsStringLiteral(BROKER_DEBIT_FILTERS.map((filter) => filter.value)),
};

type FilterValues = {
  corretor: string | null;
  situacao: (typeof BROKER_DEBIT_FILTERS)[number]["value"] | null;
};

function useDecisions() {
  const canConfirm = useCan("title:create");
  const canDecline = useIsOwner();
  return { canConfirm, canDecline };
}

function Broker({ debit }: { debit: BrokerDebit }) {
  return (
    <span className="flex flex-col items-start gap-1">
      <PartnerValue id={debit.broker_id} name={debit.broker_name} removed={REMOVED_PARTNER_LABEL} />
      <ContractLine commission={debit} />
    </span>
  );
}

function Delivery({ debit }: { debit: BrokerDebit }) {
  const canReadSales = useCan("sale:read");
  const sale = `Venda de ${formatCalendarDate(debit.sold_on)}`;
  return (
    <span className="flex flex-col items-start gap-0.5">
      {canReadSales ? <TextLink href={salePath(debit.sale_id)}>{sale}</TextLink> : <span>{sale}</span>}
      <SackQuantity value={debit.quantity} />
      <span className="text-sm">{undoneText(debit)}</span>
    </span>
  );
}

function Amounts({ debit, labeled = false }: { debit: BrokerDebit; labeled?: boolean }) {
  return (
    <span className="flex flex-col gap-0.5">
      <span className="font-medium">
        {labeled ? `${BROKER_DEBIT_TEXTS.giveBack}: ` : null}
        <Money value={debit.amount} />
      </span>
      <span className="text-sm text-muted-foreground">
        {`${BROKER_DEBIT_TEXTS.commission}: `}
        <Money value={debit.commission_amount} />
      </span>
      <span className="text-sm text-muted-foreground">
        {`${BROKER_DEBIT_TEXTS.paid}: `}
        <Money value={debit.proposed_amount} />
      </span>
    </span>
  );
}

function Situation({ debit }: { debit: BrokerDebit }) {
  const change = changeText(debit);
  return (
    <span className="flex flex-col items-start gap-1">
      <span className="flex flex-wrap gap-1.5">
        <BrokerDebitStatusBadge status={debit.status} />
        {isToCheck(debit) ? (
          <StatusBadge variant="warning" icon={TriangleAlert} label={BROKER_DEBIT_TEXTS.toCheck} />
        ) : null}
      </span>
      {change ? <span className="text-sm">{change}</span> : null}
      {debit.status === "waiting" && debit.broker_name === null ? (
        <span className="text-sm">{BROKER_DEBIT_TEXTS.removedBroker}</span>
      ) : null}
      {debit.status === "declined" ? <span className="text-sm wrap-anywhere">{declinedText(debit)}</span> : null}
      {debit.status === "confirmed" && debit.title_id !== null ? (
        <>
          <TextLink href={titleHref(debit.title_id, "receivable")}>{BROKER_DEBIT_TEXTS.seeBill}</TextLink>
          <span className="text-sm text-muted-foreground">
            {`${BROKER_DEBIT_TEXTS.open}: `}
            <Money value={debit.title_open_amount} />
          </span>
        </>
      ) : null}
    </span>
  );
}

function Summary({ debit }: { debit: BrokerDebit }) {
  return (
    <div className="flex flex-col gap-2">
      <Broker debit={debit} />
      <Delivery debit={debit} />
      <Amounts debit={debit} labeled />
      <Situation debit={debit} />
    </div>
  );
}

function RowButtons({
  debit,
  onDecide,
  onHistory,
}: {
  debit: BrokerDebit;
  onDecide: (action: BrokerDebitDecision["action"]) => void;
  onHistory: () => void;
}) {
  const { canConfirm, canDecline } = useDecisions();
  const waiting = debit.status === "waiting";
  const which = `devolução de ${formatMoney(debit.amount)} de ${brokerOf(debit)}, venda de ${formatCalendarDate(debit.sold_on)}`;
  const button = (label: string, name: string, onClick: () => void) => (
    <Button type="button" variant="outline" size="sm" className="max-md:h-11" aria-label={name} onClick={onClick}>
      {label}
    </Button>
  );
  return (
    <span className="flex flex-col gap-2">
      {waiting && canConfirm && debit.broker_name !== null
        ? button(BROKER_DEBIT_TEXTS.confirm, `Confirmar ${which}`, () => onDecide("confirm"))
        : null}
      {waiting && canDecline ? button(BROKER_DEBIT_TEXTS.decline, `Recusar ${which}`, () => onDecide("decline")) : null}
      {button(BROKER_DEBIT_TEXTS.history, `Histórico da ${which}`, onHistory)}
    </span>
  );
}

function Events({ id }: { id: string }) {
  const detail = useBrokerDebit(id);
  if (!detail.data) {
    return detail.error ? (
      <ErrorAlert message={errorMessage(detail.error)} onRetry={() => void detail.refetch()} />
    ) : (
      <LoadingState rows={4} />
    );
  }
  return (
    <>
      <Summary debit={detail.data} />
      <ol className="flex flex-col gap-3 border-t pt-4">
        {detail.data.events.map((event, index) => (
          <li key={index} className="flex flex-col gap-0.5">
            <span>{eventText(event)}</span>
            <span className="tabular-nums">{eventAmountText(event)}</span>
            <span className="text-sm text-muted-foreground">
              <DateTime value={event.at} />
              {` · ${eventPerson(event)}`}
            </span>
          </li>
        ))}
      </ol>
    </>
  );
}

function HistoryDialog({ id, onClose }: { id: string | null; onClose: () => void }) {
  const returnFocus = useReturnFocus();
  const [shown, setShown] = useState(id);
  if (id !== null && id !== shown) setShown(id);
  return (
    <Dialog open={id !== null} onOpenChange={onClose}>
      <DialogContent
        onOpenAutoFocus={returnFocus.onOpenAutoFocus}
        onCloseAutoFocus={returnFocus.onCloseAutoFocus}
      >
        <DialogHeader>
          <DialogTitle>{BROKER_DEBIT_TEXTS.historyTitle}</DialogTitle>
          <DialogDescription>{BROKER_DEBIT_TEXTS.historyDescription}</DialogDescription>
        </DialogHeader>
        {shown === null ? null : <Events id={shown} />}
      </DialogContent>
    </Dialog>
  );
}

function BrokerDebitsList() {
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(debitFilters);
  const [proposal, setProposal] = useQueryState("proposta", parseAsString);
  const debits = useBrokerDebits({
    ...pagination.apiParams,
    ...(filters.situacao === "todas" ? {} : { status: filters.situacao ?? "waiting" }),
    ...(filters.corretor ? { broker_id: filters.corretor } : {}),
  });
  const debitsError = usePageError(debits);
  const brokerMissing = useMissingPartner(filters.corretor);
  const { canConfirm, canDecline } = useDecisions();
  const [decision, setDecision] = useState<BrokerDebitDecision | null>(null);
  const [deciding, setDeciding] = useState(false);

  if (isForbidden(debitsError)) return <ForbiddenState />;

  const rows = debits.data?.data;
  const total = debits.data?.meta.total;
  const isFiltered = activeKeys.length > 0;

  const buttons = (debit: BrokerDebit) => (
    <RowButtons
      debit={debit}
      onDecide={(action) => {
        setDecision({ debit, action });
        setDeciding(true);
      }}
      onHistory={() => void setProposal(debit.id)}
    />
  );

  const helper = createDataTableColumnHelper<BrokerDebit>();
  const columns = helper.columns([
    helper.display({
      id: "broker",
      header: "Corretor · Contrato",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => <Broker debit={info.row.original} />,
    }),
    helper.display({
      id: "delivery",
      header: BROKER_DEBIT_TEXTS.delivery,
      meta: { className: "whitespace-normal" },
      cell: (info) => <Delivery debit={info.row.original} />,
    }),
    helper.display({
      id: "amount",
      header: BROKER_DEBIT_TEXTS.giveBack,
      meta: { align: "right" },
      cell: (info) => <Amounts debit={info.row.original} />,
    }),
    helper.display({
      id: "status",
      header: BROKER_DEBIT_TEXTS.status,
      meta: { className: "whitespace-normal" },
      cell: (info) => <Situation debit={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => buttons(info.row.original),
    }),
  ]);

  const asks = canDecline ? null : canConfirm ? BROKER_DEBIT_TEXTS.askDecline : BROKER_DEBIT_TEXTS.askBoth;

  return (
    <div className="flex flex-col">
      <PageHeader
        title={BROKER_DEBIT_TEXTS.title}
        count={<ListCount text={total === undefined ? null : brokerDebitCountText(total)} />}
        description={BROKER_DEBIT_TEXTS.description}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: COMMISSIONS_TEXTS.title, href: COMMISSIONS_PATH }]}
            current={BROKER_DEBIT_TEXTS.title}
          />
        }
      />
      <div className="mb-4">
        <FilterBar<FilterValues>
          values={filters}
          onChange={setFilters}
          renderFilters={(values, change) => (
            <>
              <FilterField kind="select">
                <FilterSelect
                  label={BROKER_DEBIT_TEXTS.status}
                  allLabel={BROKER_DEBIT_TEXTS.waiting}
                  options={BROKER_DEBIT_FILTERS}
                  value={values.situacao}
                  onChange={(next) =>
                    change({ situacao: BROKER_DEBIT_FILTERS.find((filter) => filter.value === next)?.value ?? null })
                  }
                />
              </FilterField>
              <FilterField kind="combobox">
                <PartnerCombobox
                  variant="filter"
                  label={BROKER_DEBIT_TEXTS.broker}
                  typeFirst="broker"
                  allLabel={brokerMissing ? MISSING_PARTNER_LABEL : undefined}
                  value={values.corretor}
                  onChange={(corretor) => change({ corretor })}
                />
              </FilterField>
            </>
          )}
          filterCount={2}
          activeCount={activeKeys.length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <DataTable<BrokerDebit>
        caption={BROKER_DEBIT_TEXTS.caption}
        columns={columns}
        data={rows}
        total={total}
        getRowId={(debit) => debit.id}
        isPending={debits.isPending}
        isFetching={debits.isFetching}
        error={debits.error}
        onRetry={() => void debits.refetch()}
        empty={
          isFiltered ? (
            <FilteredEmpty description={BROKER_DEBIT_TEXTS.filteredText} onClear={clearFilters} />
          ) : (
            <EmptyState
              icon={HandCoins}
              title={BROKER_DEBIT_TEXTS.noneTitle}
              description={BROKER_DEBIT_TEXTS.noneText}
            />
          )
        }
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(debit) => (
          <div className="flex flex-col gap-3">
            <Summary debit={debit} />
            {buttons(debit)}
          </div>
        )}
      />
      {asks && rows?.some((debit) => debit.status === "waiting") ? (
        <p className="mt-4 text-sm text-muted-foreground">{asks}</p>
      ) : null}
      <HistoryDialog id={proposal} onClose={() => void setProposal(null)} />
      {decision ? <BrokerDebitDialog decision={decision} open={deciding} onOpenChange={setDeciding} /> : null}
    </div>
  );
}

export function BrokerDebitsPage() {
  const canRead = useCanAll("commission:read", "title:read");
  return canRead ? <BrokerDebitsList /> : <ForbiddenState />;
}
