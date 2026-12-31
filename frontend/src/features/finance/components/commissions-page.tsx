"use client";

import { useQuery } from "@tanstack/react-query";
import { BadgePercent, CalendarX2, Info } from "lucide-react";
import Link from "next/link";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { StatusBadge } from "@/components/shared/status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { formatCalendarDate } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { periodDateParams, periodLabel, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { cn } from "@/lib/utils";

import { useBrokerDebits } from "../api/broker-debits";
import { useCommissions, type Commission, type CommissionTotals } from "../api/commissions";
import { contractQueryOptions } from "../api/contracts";
import type { CommissionListParams } from "../api/keys";
import { BROKER_DEBIT_TEXTS, debitsToCheckText, waitingDebitsText } from "../lib/broker-debits";
import {
  COMMISSION_STATUSES,
  COMMISSION_STATUS_TEXTS,
  WITHOUT_DUE_DATE_LABEL,
  commissionCountText,
  rateShort,
} from "../lib/brokerage";
import { NO_NUMBER_TEXT, contractShortName } from "../lib/contracts";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { MISSING_PARTNER_LABEL, useMissingPartner } from "../lib/missing-records";
import { isForbidden } from "../lib/page-errors";
import {
  BROKER_DEBITS_PATH,
  COMMERCIAL_PATHS,
  contractPath,
  partnerPath,
  purchasePath,
  salePath,
  titleHref,
} from "../lib/paths";
import { BrokerDueDateDialog } from "./broker-due-date-dialog";
import { CommissionStatusBadge, ContractKindBadge, OverdueBadge } from "./finance-badges";
import { FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { usePartnerChipName } from "../lib/filter-names";
import { RowActions, type RowAction } from "./row-actions";
import { byEncontro } from "../lib/encontro-texts";
import { TextLink } from "@/components/shared/text-link";

export const COMMISSIONS_TEXTS = {
  title: "Comissões",
  description:
    "O que os corretores ganham nas entregas dos contratos. Cada contrato com corretor tem uma conta a pagar, que cresce com as comissões.",
  caption: "Lista de comissões dos corretores",
  broker: "Corretor",
  allBrokers: "Todos os corretores",
  status: "Situação",
  noneTitle: "Nenhuma comissão",
  noneText:
    "As comissões aparecem quando uma compra ou uma venda de um contrato com corretor é registrada. Para ter uma, escolha o corretor no contrato.",
  seeContracts: "Ver contratos",
  filteredText:
    "Nenhuma comissão corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  revertedLine:
    "Revertida: a entrega foi desfeita depois de a comissão ser paga. O valor continua na conta do corretor, para você acertar à mão.",
  canceledLine:
    "Comissões de compras desfeitas antes do pagamento são canceladas e saem da conta do corretor. As de vendas canceladas ficam como Estornadas, e o que ainda não foi pago sai da conta.",
  brokerageChip: "Só desta corretagem",
  purchase: "Compra",
  sale: "Venda",
  fixed: "Valor fixo do contrato",
  paid: "Paga",
  offset: "Compensada",
  seeContract: "Ver o contrato",
  seeDelivery: "Ver a entrega",
  seePayable: "Ver a conta a pagar",
  setDate: "Definir a data de pagamento",
};

export const COMMISSION_TOTALS = [
  { key: "earned", label: "Ganho", title: "A soma das comissões ganhas nas entregas." },
  {
    key: "without_due_date",
    label: "A pagar, sem data",
    title: "A parte que é de corretagens que ainda não têm data de pagamento.",
  },
  { key: "open", label: "Em aberto", title: "O que falta pagar nas contas a pagar dos corretores." },
  { key: "settled", label: "Pago", title: "O que já foi pago nessas contas." },
] as const satisfies readonly { key: keyof CommissionTotals; label: string; title: string }[];

export const DEFAULT_COMMISSION_PERIOD = "todos";

const commissionFilters = {
  corretor: parseAsString,
  situacao: parseAsStringLiteral(COMMISSION_STATUSES),
  contrato: parseAsString,
  corretagem: parseAsString,
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  corretor: string | null;
  situacao: (typeof COMMISSION_STATUSES)[number] | null;
};

const STATUS_OPTIONS = COMMISSION_STATUSES.map((status) => ({
  value: status,
  label: COMMISSION_STATUS_TEXTS[status].filter,
}));

function brokerOf(commission: Pick<Commission, "broker_name">): string {
  return commission.broker_name ?? REMOVED_PARTNER_LABEL;
}

export function commissionMenuLabel(commission: Pick<Commission, "broker_name" | "earned_on">): string {
  return `Ações da comissão de ${brokerOf(commission)} em ${formatCalendarDate(commission.earned_on)}`;
}

function contractOf(commission: Commission) {
  return { number: commission.contract_number, partner_name: commission.contract_partner_name };
}

type OfContract = Pick<
  Commission,
  "contract_id" | "contract_number" | "contract_kind" | "contract_partner_name" | "product_name" | "harvest_name"
>;

export function ContractLine({ commission }: { commission: OfContract }) {
  const canReadContracts = useCan("contract:read");
  const partner = commission.contract_partner_name ?? REMOVED_PARTNER_LABEL;
  const name = commission.contract_number ? `${commission.contract_number} · ${partner}` : partner;
  const details = [commission.product_name, commission.harvest_name].filter(Boolean).join(" · ");
  return (
    <span className="flex flex-col items-start gap-0.5 text-sm">
      <span className="flex flex-wrap items-center gap-1.5">
        {commission.contract_kind ? <ContractKindBadge kind={commission.contract_kind} /> : null}
        {canReadContracts ? (
          <TextLink href={contractPath(commission.contract_id)} className="wrap-anywhere">
            {name}
          </TextLink>
        ) : (
          <span className="wrap-anywhere">{name}</span>
        )}
        {commission.contract_number ? null : <span className="text-muted-foreground">{NO_NUMBER_TEXT}</span>}
      </span>
      {details ? <span className="text-muted-foreground wrap-anywhere">{details}</span> : null}
    </span>
  );
}

function BrokerName({ commission }: { commission: Commission }) {
  const canReadPartners = useCan("partner:read");
  if (commission.broker_name === null) return <>{REMOVED_PARTNER_LABEL}</>;
  return canReadPartners ? (
    <TextLink href={partnerPath(commission.broker_id)} className="wrap-anywhere">
      {commission.broker_name}
    </TextLink>
  ) : (
    <span className="wrap-anywhere">{commission.broker_name}</span>
  );
}

function isSale(commission: Commission): boolean {
  return commission.origin === "sale" || commission.origin === "sale_allocation";
}

function deliveryHref(commission: Commission): string | null {
  if (commission.origin === "sale_allocation") return commission.origin_sale_id ? salePath(commission.origin_sale_id) : null;
  if (!commission.origin_id) return null;
  if (commission.origin === "purchase") return purchasePath(commission.origin_id);
  if (commission.origin === "sale") return salePath(commission.origin_id);
  return null;
}

function deliveryWord(commission: Commission): string {
  if (commission.origin === "purchase") return COMMISSIONS_TEXTS.purchase;
  if (isSale(commission)) return COMMISSIONS_TEXTS.sale;
  return COMMISSIONS_TEXTS.fixed;
}

function useDeliveryRead(commission: Commission): boolean {
  const canReadPurchases = useCan("purchase:read");
  const canReadSales = useCan("sale:read");
  return commission.origin === "purchase" ? canReadPurchases : isSale(commission) ? canReadSales : false;
}

function DeliveryCell({ commission }: { commission: Commission }) {
  const canRead = useDeliveryRead(commission);
  const href = deliveryHref(commission);
  const word = deliveryWord(commission);
  return (
    <span className="flex flex-col items-start">
      {href && canRead ? <TextLink href={href}>{word}</TextLink> : <span>{word}</span>}
      <span className="text-sm text-muted-foreground">
        <DateTime value={commission.earned_on} format="date" />
      </span>
    </span>
  );
}

function DebitsNotice({
  status,
  text,
  href,
  which,
}: {
  status: "waiting" | "to_check";
  text: (count: number) => string;
  href: string;
  which: string;
}) {
  const count = useBrokerDebits({ status, per_page: 1 }).data?.meta.total;
  if (!count) return null;
  return (
    <Alert variant="info" role="status" className="mb-4">
      <Info aria-hidden="true" />
      <AlertDescription>
        {text(count)}{" "}
        <Link href={href} className="font-medium">
          {BROKER_DEBIT_TEXTS.see} <span className="sr-only">{which}</span>
        </Link>
      </AlertDescription>
    </Alert>
  );
}

export function NoDateMark() {
  return <StatusBadge variant="warning" icon={CalendarX2} label={WITHOUT_DUE_DATE_LABEL} />;
}

function PaymentLine({ commission, today }: { commission: Commission; today: string }) {
  if (commission.status === "canceled" || commission.status === "reversed") return null;
  if (commission.title_status === "settled") {
    if (commission.title_offset_only) return <span className="text-sm">{COMMISSIONS_TEXTS.offset}</span>;
    const offset = commission.title_encontro_amount;
    const text = offset ? `${COMMISSIONS_TEXTS.paid} · ${byEncontro(offset)}` : COMMISSIONS_TEXTS.paid;
    return <span className="text-sm">{text}</span>;
  }
  if (!commission.due_on) return <NoDateMark />;
  const overdue = commission.due_on < today && commission.title_status !== null;
  return (
    <span className="flex flex-wrap items-center gap-1.5 text-sm">
      <span className="tabular-nums">{`A pagar em ${formatCalendarDate(commission.due_on)}`}</span>
      {overdue ? <OverdueBadge /> : null}
    </span>
  );
}

function StatusCell({ commission, today }: { commission: Commission; today: string }) {
  return (
    <span className="flex flex-col items-start gap-1">
      <CommissionStatusBadge status={commission.status} />
      <PaymentLine commission={commission} today={today} />
    </span>
  );
}

function Totals({ totals, busy }: { totals: CommissionTotals | undefined; busy: boolean }) {
  if (!totals) {
    return (
      <div role="status" aria-busy="true" className="grid grid-cols-2 gap-3 md:grid-cols-4">
        <span className="sr-only">Carregando…</span>
        {COMMISSION_TOTALS.map((total) => (
          <Skeleton key={total.key} className="h-12" />
        ))}
      </div>
    );
  }
  return (
    <dl
      className={cn("grid grid-cols-2 gap-3 md:grid-cols-4", busy && "opacity-60")}
      aria-busy={busy || undefined}
    >
      {COMMISSION_TOTALS.map((total) => (
        <div key={total.key} className="flex flex-col gap-0.5" title={total.title}>
          <dt className="text-sm text-muted-foreground">{total.label}</dt>
          <dd className="text-lg font-semibold tabular-nums">
            <Money value={totals[total.key]} />
          </dd>
          {total.key === "settled" && totals.settled_by_encontro ? (
            <dd className="text-sm text-muted-foreground">{byEncontro(totals.settled_by_encontro)}</dd>
          ) : null}
        </div>
      ))}
    </dl>
  );
}

function useCommissionActions() {
  const canReadContracts = useCan("contract:read");
  const canReadTitles = useCan("title:read");
  const canUpdateContracts = useCan("contract:update");
  const canReadPurchases = useCan("purchase:read");
  const canReadSales = useCan("sale:read");
  return (commission: Commission, onSetDate: () => void): RowAction[] => {
    const href = deliveryHref(commission);
    const canReadDelivery =
      commission.origin === "purchase" ? canReadPurchases : isSale(commission) ? canReadSales : false;
    return [
      ...(canReadContracts
        ? [{ kind: "link" as const, label: COMMISSIONS_TEXTS.seeContract, href: contractPath(commission.contract_id) }]
        : []),
      ...(href && canReadDelivery ? [{ kind: "link" as const, label: COMMISSIONS_TEXTS.seeDelivery, href }] : []),
      ...(canReadTitles && commission.title_id
        ? [{ kind: "link" as const, label: COMMISSIONS_TEXTS.seePayable, href: titleHref(commission.title_id, "payable") }]
        : []),
      ...(canUpdateContracts && commission.due_on === null
        ? [{ kind: "select" as const, label: COMMISSIONS_TEXTS.setDate, onSelect: onSetDate }]
        : []),
    ];
  };
}

function useContractChip(contractId: string | null, listed: Commission | undefined): string | null {
  const canReadContracts = useCan("contract:read");
  const contract = useQuery({
    ...contractQueryOptions(contractId ?? ""),
    enabled: contractId !== null && !listed && canReadContracts,
    retry: false,
  });
  if (listed) return contractShortName(contractOf(listed));
  return contract.data ? contractShortName(contract.data) : null;
}

function CommissionsList() {
  const canReadContracts = useCan("contract:read");
  const canReadTitles = useCan("title:read");
  const showsDebits = Boolean(useBrokerDebits({ per_page: 1 }, { enabled: canReadTitles }).data?.meta.total);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(commissionFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_COMMISSION_PERIOD, allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const fromRecord = filters.contrato !== null || filters.corretagem !== null;
  const periodValue: PeriodValue = fromRecord ? { preset: "todos", from: null, to: null } : period.value;
  const params: CommissionListParams = {
    ...pagination.apiParams,
    ...periodDateParams(periodValue, today),
    ...(filters.corretor ? { broker_id: filters.corretor } : {}),
    ...(filters.situacao ? { status: filters.situacao } : {}),
    ...(filters.contrato ? { contract_id: filters.contrato } : {}),
    ...(filters.corretagem ? { brokerage_id: filters.corretagem } : {}),
  };
  const commissions = useCommissions(params);
  const commissionsError = usePageError(commissions);
  const brokerMissing = useMissingPartner(filters.corretor);
  const brokerName = usePartnerChipName(filters.corretor);
  const rows = commissions.data?.data;
  const chipName = useContractChip(
    filters.contrato,
    rows?.find((row) => row.contract_id === filters.contrato),
  );
  const actionsFor = useCommissionActions();
  const [dating, setDating] = useState<string | null>(null);
  const [dateOpen, setDateOpen] = useState(false);

  if (isForbidden(commissionsError)) return <ForbiddenState />;

  const periodChanged = periodValue.preset !== DEFAULT_COMMISSION_PERIOD;
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const total = commissions.data?.meta.total;
  const totals = commissions.data?.meta.totals;

  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };

  const openDate = (contractId: string) => {
    setDating(contractId);
    setDateOpen(true);
  };

  const menu = (commission: Commission) => (
    <RowActions
      label={commissionMenuLabel(commission)}
      actions={actionsFor(commission, () => openDate(commission.contract_id))}
    />
  );

  const helper = createDataTableColumnHelper<Commission>();
  const columns = helper.columns([
    helper.display({
      id: "broker",
      header: "Corretor · Contrato",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col items-start gap-1">
          <BrokerName commission={info.row.original} />
          <ContractLine commission={info.row.original} />
        </span>
      ),
    }),
    helper.display({
      id: "delivery",
      header: "Entrega",
      cell: (info) => <DeliveryCell commission={info.row.original} />,
    }),
    helper.display({
      id: "rate",
      header: "Comissão",
      meta: { align: "right" },
      cell: (info) => (
        <span className="flex flex-col items-end">
          <span className="tabular-nums">{rateShort(info.row.original.rate)}</span>
          <span className="lg:hidden">
            <Money value={info.row.original.value} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "value",
      header: "Valor",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <Money value={info.row.original.value} />,
    }),
    helper.display({
      id: "status",
      header: "Situação / pagamento",
      cell: (info) => <StatusCell commission={info.row.original} today={today} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => menu(info.row.original),
    }),
  ]);

  const values: FilterValues = { period: periodValue, corretor: filters.corretor, situacao: filters.situacao };
  const apply = ({ period: nextPeriod, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextPeriod !== period.value) period.setValue(nextPeriod);
  };

  const statusText = STATUS_OPTIONS.find((option) => option.value === filters.situacao)?.label ?? null;
  const filterChips: FilterChip[] = [
    ...(statusText
      ? [
          {
            key: "situacao",
            label: COMMISSIONS_TEXTS.status,
            value: statusText,
            show: "phone" as const,
            onRemove: () => setFilters({ situacao: null }),
          },
        ]
      : []),
    ...(brokerName
      ? [
          {
            key: "corretor",
            label: COMMISSIONS_TEXTS.broker,
            value: brokerMissing ? MISSING_PARTNER_LABEL : brokerName,
            show: "phone" as const,
            onRemove: () => setFilters({ corretor: null }),
          },
        ]
      : []),
    ...(periodChanged
      ? [
          {
            key: "periodo",
            label: "Período",
            value: periodLabel(periodValue, "Período"),
            show: "phone" as const,
            onRemove: () => period.setValue({ preset: DEFAULT_COMMISSION_PERIOD, from: null, to: null }),
          },
        ]
      : []),
  ];

  const linkChips: FilterChip[] = [
    ...(filters.contrato
      ? [
          {
            key: "contrato",
            label: `Só deste contrato: ${chipName ?? ""}`.trim(),
            onRemove: () => setFilters({ contrato: null }),
          },
        ]
      : []),
    ...(filters.corretagem
      ? [
          {
            key: "corretagem",
            label: COMMISSIONS_TEXTS.brokerageChip,
            onRemove: () => setFilters({ corretagem: null }),
          },
        ]
      : []),
  ];

  const filterArea: ReactNode = (
    <FilterBar<FilterValues>
      values={values}
      onChange={apply}
      renderFilters={(draft, change) => (
        <>
          <FilterField kind="period">
            <PeriodFilter value={draft.period} allowAll onChange={(next) => change({ period: next })} />
          </FilterField>
          <FilterField kind="combobox">
            <PartnerCombobox
              variant="filter"
              label={COMMISSIONS_TEXTS.broker}
              typeFirst="broker"
              allLabel={brokerMissing && draft.corretor === filters.corretor ? MISSING_PARTNER_LABEL : undefined}
              allOptionLabel={COMMISSIONS_TEXTS.allBrokers}
              value={draft.corretor}
              onChange={(corretor) => change({ corretor })}
            />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label={COMMISSIONS_TEXTS.status}
              allLabel="Todas"
              options={STATUS_OPTIONS}
              value={draft.situacao}
              onChange={(next) => change({ situacao: COMMISSION_STATUSES.find((each) => each === next) ?? null })}
            />
          </FilterField>
        </>
      )}
      chips={[...linkChips, ...filterChips]}
      filterCount={3}
      activeCount={
        activeKeys.filter((key) => key !== "contrato" && key !== "corretagem").length + (periodChanged ? 1 : 0)
      }
      isFiltered={isFiltered}
      onClear={clearAll}
    />
  );

  const empty = isFiltered ? (
    <FilteredEmpty description={COMMISSIONS_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={BadgePercent}
      title={COMMISSIONS_TEXTS.noneTitle}
      description={COMMISSIONS_TEXTS.noneText}
      action={
        canReadContracts ? (
          <Button asChild variant="outline">
            <Link href={COMMERCIAL_PATHS.contracts}>{COMMISSIONS_TEXTS.seeContracts}</Link>
          </Button>
        ) : undefined
      }
    />
  );

  const hasReverted = (rows ?? []).some((row) => row.status === "reverted");

  return (
    <div className="flex flex-col">
      <PageHeader
        title={COMMISSIONS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : commissionCountText(total)} />}
        description={COMMISSIONS_TEXTS.description}
        links={showsDebits ? [{ label: BROKER_DEBIT_TEXTS.link, href: BROKER_DEBITS_PATH }] : []}
      />
      {showsDebits ? (
        <>
          <DebitsNotice
            status="waiting"
            text={waitingDebitsText}
            href={`${BROKER_DEBITS_PATH}?situacao=waiting`}
            which="as devoluções de corretor"
          />
          <DebitsNotice
            status="to_check"
            text={debitsToCheckText}
            href={`${BROKER_DEBITS_PATH}?situacao=to_check`}
            which="as devoluções a conferir"
          />
        </>
      ) : null}
      <div className="mb-4 flex flex-col gap-3">
        {filterArea}
      </div>
      <div className="mb-4">
        <Totals totals={totals} busy={commissions.isPlaceholderData} />
      </div>
      <DataTable<Commission>
        caption={COMMISSIONS_TEXTS.caption}
        columns={columns}
        data={rows}
        total={total}
        getRowId={(commission) => commission.id}
        isPending={commissions.isPending}
        isFetching={commissions.isFetching}
        error={commissions.error}
        onRetry={() => void commissions.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(commission) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-2">
              <span className="min-h-11 min-w-0 pt-2.5">
                <BrokerName commission={commission} />
              </span>
              {menu(commission)}
            </div>
            <ContractLine commission={commission} />
            <span className="text-sm">
              {`${deliveryWord(commission)} de `}
              <DateTime value={commission.earned_on} format="date" />
            </span>
            <span className="text-sm tabular-nums">
              {`${rateShort(commission.rate)} · `}
              <Money value={commission.value} />
            </span>
            <StatusCell commission={commission} today={today} />
          </div>
        )}
      />
      {rows !== undefined ? (
        <div className="mt-4 flex flex-col gap-1 text-sm text-muted-foreground">
          {hasReverted ? <p>{COMMISSIONS_TEXTS.revertedLine}</p> : null}
          <p>{COMMISSIONS_TEXTS.canceledLine}</p>
        </div>
      ) : null}
      <BrokerDueDateDialog
        open={dateOpen}
        onOpenChange={setDateOpen}
        contractId={dating}
        onGone={(message) => {
          if (message) notify.error(message);
          void commissions.refetch();
        }}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function CommissionsPage() {
  const canRead = useCan("commission:read");
  return canRead ? <CommissionsList /> : <ForbiddenState />;
}
