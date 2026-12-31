"use client";

import { Clock, Percent } from "lucide-react";
import Link from "next/link";
import { useRouter } from "next/navigation";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import { useEffect, useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar, useInsideFilterSheet } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { PartnerCombobox } from "@/components/shared/partner-combobox";
import { PeriodFilter } from "@/components/shared/period-filter";
import { FilterField } from "@/components/shared/filter-field";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { useCan } from "@/lib/account/active-company-context";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodDateParams, periodLabel, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { useMediaQuery } from "@/lib/use-media-query";

import {
  usePurchaseWithholdings,
  useTaxMonthNotices,
  useWithholdingTaxes,
  type WithheldAmount,
  type WithheldTotal,
} from "../api/withholdings";
import { producerName } from "../lib/commercial";
import { MISSING_PARTNER_LABEL, useMissingPartner } from "../lib/missing-records";
import { usePartnerChipName } from "../lib/filter-names";
import { phoneChips } from "../lib/phone-chips";
import { isForbidden } from "../lib/page-errors";
import { REMOVED_PRODUCT_LABEL } from "../lib/labels";
import { WITHHOLDING_PATHS, purchasePath, titleHref } from "../lib/paths";
import { isOnSeveralGuides } from "../lib/withholding-guides";
import {
  competenceText,
  monthText,
  withholdingCountText,
  withholdingLabel,
  type TaxMonthNotice,
} from "../lib/withholdings";
import { TitleBadges, WithholdingStatusBadge } from "./finance-badges";
import { PeriodGuides } from "./period-guides";
import { FilteredEmpty } from "@/components/shared/list-parts";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";
import { WaitingForNote } from "./waiting-for-note";
import { WithholdingsNav } from "./withholdings-nav";

export const WITHHOLDINGS_TEXTS = {
  title: "Impostos retidos",
  description: "O que a companhia reteve dos produtores nas compras de grão e paga ao governo.",
  caption: "Impostos retidos no período",
  totals: "Totais do período",
  totalsCaption: "Totais do período por imposto",
  tax: "Imposto",
  withheldInPeriod: "Retido no período",
  reverted: "Revertido",
  total: "Total",
  emptyTitle: "Nenhum imposto retido neste período",
  emptyText:
    "As compras de grão com imposto retido aparecem aqui, com o total de cada imposto. Confira o período ou os filtros.",
  seeTaxes: "Ver os impostos cadastrados",
  filteredText:
    "Nenhuma retenção corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  revertedLine:
    "Revertido: a compra foi desfeita, ou deixou de reter o imposto, depois de a guia do mês ser paga, mesmo em parte. O valor continua nessa guia, para o contador compensar. O sistema não tira esse valor de outro mês.",
  canceledLine: "Compras desfeitas antes de o mês ser pago saem desta lista, e o valor sai da guia do mês.",
  categoryLine: "O que já foi retido de cada compra também está em Contas a pagar, na categoria “Impostos retidos”.",
  missingTax: "Imposto não encontrado",
  periodBy: "Período por",
  competence: "Competência",
  purchaseDate: "Data da compra",
  periodByHelp: "Competência é o mês da nota fiscal.",
  monthColumn: "Competência e vencimento",
  openMonthTitle: ", abrir a guia do mês",
  inactive: "(inativo)",
};

const DEFAULT_PERIOD = "mes";

const STATUSES = ["withheld", "reverted"] as const;
type StatusFilter = (typeof STATUSES)[number];

const STATUS_OPTIONS = [
  { value: "withheld", label: "Retidas" },
  { value: "reverted", label: "Revertidas" },
] as const;

const PERIOD_BY = ["compra"] as const;
type PeriodBy = (typeof PERIOD_BY)[number];

const PERIOD_BY_OPTIONS = [{ value: "compra", label: WITHHOLDINGS_TEXTS.purchaseDate }] as const;

function pendingLine(month: string): string {
  return `Passa para ${monthText(month)}: a nota fiscal indica outro mês, mas o valor ainda não foi movido para ele.`;
}

const filterParsers = {
  por: parseAsStringLiteral(PERIOD_BY),
  imposto: parseAsString,
  produtor: parseAsString,
  situacao: parseAsStringLiteral(STATUSES),
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  por: PeriodBy | null;
  imposto: string | null;
  produtor: string | null;
  situacao: StatusFilter | null;
};

function PendingMark({ notice, phone }: { notice: TaxMonthNotice; phone: boolean }) {
  return (
    <span className="flex flex-col items-start gap-1">
      <Tooltip>
        <TooltipTrigger asChild>
          <Badge variant="outline" tabIndex={0}>
            <Clock aria-hidden="true" data-icon="inline-start" />
            {notice.mark}
          </Badge>
        </TooltipTrigger>
        <TooltipContent className="max-w-xs">{notice.sentence}</TooltipContent>
      </Tooltip>
      {phone ? <span className="text-sm text-muted-foreground">{notice.sentence}</span> : null}
    </span>
  );
}

function MonthGuide({
  row,
  notice,
  today,
  split,
  phone = false,
}: {
  row: WithheldAmount;
  notice: TaxMonthNotice | null;
  today: string;
  split: boolean;
  phone?: boolean;
}) {
  const canRead = useCan("title:read");
  const competence = competenceText(row.competence);
  const number = row.title_number ?? 1;
  const sentence =
    row.due_on === null ? (
      <span className="whitespace-nowrap">{competence}</span>
    ) : (
      <>
        <span className="whitespace-nowrap">{`${competence} ·`}</span>{" "}
        {split || number > 1 ? (
          <>
            <span className="whitespace-nowrap">{`guia ${number} ·`}</span>{" "}
          </>
        ) : null}
        <span className="whitespace-nowrap">
          {"vence "}
          <DateTime value={row.due_on} format="date" />
        </span>
      </>
    );
  const overdue =
    (row.title_status === "open" || row.title_status === "partial") && row.due_on !== null && row.due_on < today;
  return (
    <span className="flex flex-col items-start gap-1">
      <span className={phone ? "flex flex-wrap items-center gap-x-2 gap-y-1" : "flex flex-col items-start gap-1"}>
        {row.title_id !== null && canRead ? (
          <TextLink
            href={titleHref(row.title_id, "payable")}
            className="inline-flex min-h-11 flex-wrap items-center gap-x-1 lg:min-h-0"
          >
            {sentence}
            <span className="sr-only">{WITHHOLDINGS_TEXTS.openMonthTitle}</span>
          </TextLink>
        ) : (
          <span className="inline-flex flex-wrap items-center gap-x-1">{sentence}</span>
        )}
        {row.title_id !== null && row.title_status ? (
          <TitleBadges
            status={row.title_status}
            overdue={overdue}
            difference={row.title_difference}
            kind="payable"
          />
        ) : null}
      </span>
      {notice ? <PendingMark notice={notice} phone={phone} /> : null}
    </span>
  );
}

function PeriodByFilter({ value, onChange }: { value: PeriodBy | null; onChange: (next: PeriodBy | null) => void }) {
  const inSheet = useInsideFilterSheet();
  return (
    <FilterSelect
      label={WITHHOLDINGS_TEXTS.periodBy}
      allLabel={WITHHOLDINGS_TEXTS.competence}
      options={PERIOD_BY_OPTIONS}
      value={value}
      description={inSheet ? WITHHOLDINGS_TEXTS.periodByHelp : undefined}
      onChange={(next) => onChange(PERIOD_BY.find((option) => option === next) ?? null)}
    />
  );
}

function StatusCell({ row }: { row: WithheldAmount }) {
  return (
    <WithholdingStatusBadge
      status={row.status}
      title={row.status === "reverted" ? WITHHOLDINGS_TEXTS.revertedLine : undefined}
    />
  );
}

function TotalsBlock({ totals, isDesktop }: { totals: readonly WithheldTotal[]; isDesktop: boolean }) {
  if (totals.length === 0) return null;
  const sum = totals.reduce(
    (all, total) => ({ amount: all.amount + total.amount, reverted: all.reverted + total.reverted }),
    { amount: 0, reverted: 0 },
  );
  return (
    <section aria-labelledby="totais-do-periodo" className="mb-4 flex flex-col gap-2">
      <h2 id="totais-do-periodo" className="text-base font-semibold">
        {WITHHOLDINGS_TEXTS.totals}
      </h2>
      {isDesktop ? (
        <div className="max-w-2xl surface">
          <Table>
            <caption className="sr-only">{WITHHOLDINGS_TEXTS.totalsCaption}</caption>
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead scope="col" className="rounded-tl-lg bg-muted px-3">
                  {WITHHOLDINGS_TEXTS.tax}
                </TableHead>
                <TableHead scope="col" className="bg-muted px-3 text-right">
                  {WITHHOLDINGS_TEXTS.withheldInPeriod}
                </TableHead>
                <TableHead scope="col" className="rounded-tr-lg bg-muted px-3 text-right">
                  {WITHHOLDINGS_TEXTS.reverted}
                </TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {totals.map((total) => (
                <TableRow key={total.tax_id} className="h-10 hover:bg-transparent">
                  <TableHead scope="row" className="px-3 font-normal whitespace-normal wrap-anywhere">
                    {total.name}
                  </TableHead>
                  <TableCell className="px-3 text-right tabular-nums">
                    <Money value={total.amount} />
                  </TableCell>
                  <TableCell className="px-3 text-right tabular-nums">
                    <Money value={total.reverted} />
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
            {totals.length > 1 ? (
              <TableFooter>
                <TableRow className="hover:bg-transparent">
                  <TableHead scope="row" className="px-3 font-semibold">
                    {WITHHOLDINGS_TEXTS.total}
                  </TableHead>
                  <TableCell className="px-3 text-right font-semibold tabular-nums">
                    <Money value={sum.amount} />
                  </TableCell>
                  <TableCell className="px-3 text-right font-semibold tabular-nums">
                    <Money value={sum.reverted} />
                  </TableCell>
                </TableRow>
              </TableFooter>
            ) : null}
          </Table>
        </div>
      ) : (
        <ul aria-label={WITHHOLDINGS_TEXTS.totalsCaption} className="divide-y surface">
          {[...totals, ...(totals.length > 1 ? [{ tax_id: "total", name: WITHHOLDINGS_TEXTS.total, ...sum }] : [])].map(
            (total) => (
              <li key={total.tax_id} className="flex flex-col gap-1 p-3">
                <h3 className="font-medium wrap-anywhere">{total.name}</h3>
                <dl className="grid grid-cols-[auto_1fr] gap-x-4 text-sm">
                  <dt>{WITHHOLDINGS_TEXTS.withheldInPeriod}</dt>
                  <dd className="text-right">
                    <Money value={total.amount} />
                  </dd>
                  <dt>{WITHHOLDINGS_TEXTS.reverted}</dt>
                  <dd className="text-right">
                    <Money value={total.reverted} />
                  </dd>
                </dl>
              </li>
            ),
          )}
        </ul>
      )}
    </section>
  );
}

function TotalsSkeleton() {
  return (
    <div className="mb-4 flex max-w-2xl flex-col gap-2">
      <Skeleton className="h-5 w-40" />
      <Skeleton className="h-20" />
    </div>
  );
}

function WithholdingsList() {
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const canReadTaxes = useCan("withholding_tax:read");
  const canReadTitles = useCan("title:read");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(filterParsers);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: DEFAULT_PERIOD });
  const [today] = useState(() => todayInBrasilia());
  const [announce, setAnnounce] = useState(false);
  const { from = today, to = today } = periodDateParams(period.value, today);
  const ofTax = filters.imposto ? { tax_id: filters.imposto } : {};
  const withholdings = usePurchaseWithholdings({
    ...pagination.apiParams,
    from,
    to,
    period: filters.por === "compra" ? "purchased_on" : "competence",
    ...ofTax,
    ...(filters.produtor ? { producer_id: filters.produtor } : {}),
    ...(filters.situacao ? { status: filters.situacao } : {}),
  });
  const taxes = useWithholdingTaxes(undefined, { enabled: canReadTaxes });
  const partnerMissing = useMissingPartner(filters.produtor);
  const partnerChipName = usePartnerChipName(filters.produtor);
  const noticeOf = useTaxMonthNotices(withholdings.data?.data ?? []);
  const taxMissing =
    filters.imposto !== null && taxes.data !== undefined && !taxes.data.data.some((tax) => tax.id === filters.imposto);

  if (isForbidden(withholdings.error)) return <ForbiddenState />;

  const taxOptions = (taxes.data?.data ?? []).map((tax) => ({
    value: tax.id,
    label: tax.active ? tax.name : `${tax.name} ${WITHHOLDINGS_TEXTS.inactive}`,
  }));
  const periodChanged = period.value.preset !== DEFAULT_PERIOD;
  const otherFiltered = activeKeys.length > 0;
  const isFiltered = otherFiltered || periodChanged;

  const clearAll = () => {
    setAnnounce(true);
    clearFilters();
    void setPeriodKeys(null);
  };

  const values: FilterValues = {
    period: period.value,
    por: filters.por,
    imposto: filters.imposto,
    produtor: filters.produtor,
    situacao: filters.situacao,
  };

  const apply = ({ period: nextPeriod, ...rest }: FilterValues) => {
    setAnnounce(true);
    setFilters(rest);
    if (nextPeriod !== period.value) period.setValue(nextPeriod);
  };

  const filterChips = phoneChips([
    {
      key: "periodo",
      label: "Período",
      value: periodChanged ? periodLabel(period.value, "Período") : null,
      onRemove: () => {
        setAnnounce(true);
        period.setValue({ preset: DEFAULT_PERIOD, from: null, to: null });
      },
    },
    {
      key: "por",
      label: WITHHOLDINGS_TEXTS.periodBy,
      value: filters.por === "compra" ? WITHHOLDINGS_TEXTS.purchaseDate : null,
      onRemove: () => apply({ ...values, por: null }),
    },
    {
      key: "situacao",
      label: "Situação",
      value: STATUS_OPTIONS.find((option) => option.value === filters.situacao)?.label ?? null,
      onRemove: () => apply({ ...values, situacao: null }),
    },
    {
      key: "imposto",
      label: "Imposto",
      value:
        !canReadTaxes || filters.imposto === null
          ? null
          : taxMissing
            ? WITHHOLDINGS_TEXTS.missingTax
            : (taxOptions.find((option) => option.value === filters.imposto)?.label ?? null),
      onRemove: () => apply({ ...values, imposto: null }),
    },
    {
      key: "produtor",
      label: "Produtor",
      value: partnerMissing ? MISSING_PARTNER_LABEL : partnerChipName,
      onRemove: () => apply({ ...values, produtor: null }),
    },
  ]);

  const filterArea = (
    <FilterBar<FilterValues>
      values={values}
      onChange={apply}
      renderFilters={(draft, change) => (
        <>
          <FilterField kind="period">
            <PeriodFilter value={draft.period} active={draft.period.preset !== DEFAULT_PERIOD} onChange={(next) => change({ period: next })} />
          </FilterField>
          <FilterField kind="select">
            <PeriodByFilter value={draft.por} onChange={(next) => change({ por: next })} />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label="Situação"
              allLabel="Todas"
              options={STATUS_OPTIONS}
              value={draft.situacao}
              onChange={(next) => change({ situacao: STATUSES.find((status) => status === next) ?? null })}
            />
          </FilterField>
          {canReadTaxes ? (
            <FilterField kind="select">
              <FilterSelect
                label="Imposto"
                allLabel={taxMissing && draft.imposto === filters.imposto ? WITHHOLDINGS_TEXTS.missingTax : "Todos"}
                allOptionLabel="Todos os impostos"
                options={taxOptions}
                value={draft.imposto}
                onChange={(next) => change({ imposto: next })}
              />
            </FilterField>
          ) : null}
          <FilterField kind="combobox">
            <PartnerCombobox
              variant="filter"
              label="Produtor"
              allLabel={partnerMissing && draft.produtor === filters.produtor ? MISSING_PARTNER_LABEL : undefined}
              allOptionLabel="Todos os produtores"
              value={draft.produtor}
              onChange={(next) => change({ produtor: next })}
            />
          </FilterField>
        </>
      )}
      chips={filterChips}
      filterCount={canReadTaxes ? 5 : 4}
      activeCount={activeKeys.length + (periodChanged ? 1 : 0)}
      isFiltered={isFiltered}
      onClear={clearAll}
    />
  );

  const isSplit = (row: WithheldAmount) => isOnSeveralGuides(row, withholdings.data?.data ?? []);
  const menuLabel = (row: WithheldAmount) =>
    `Ações do imposto ${row.tax_name} da compra de ${producerName(row)}${isSplit(row) ? `, guia ${row.title_number ?? 1}` : ""}`;
  const actions = (row: WithheldAmount): RowAction[] => [
    { kind: "link", label: "Ver compra", href: purchasePath(row.purchase_id) },
    ...(canReadTitles && row.title_id
      ? [{ kind: "link" as const, label: "Ver a guia do mês", href: titleHref(row.title_id, "payable") }]
      : []),
  ];

  const helper = createDataTableColumnHelper<WithheldAmount>();
  const columns = helper.columns([
    helper.display({
      id: "purchase",
      header: "Compra",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          <TextLink href={purchasePath(info.row.original.purchase_id)} className="wrap-anywhere">
            {producerName(info.row.original)}
          </TextLink>
          <span className="text-sm text-muted-foreground">
            <DateTime value={info.row.original.purchased_on} format="date" />
          </span>
          <span className="text-sm tabular-nums lg:hidden">
            <Money value={info.row.original.gross_value} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "product",
      header: "Produto",
      meta: { className: "whitespace-normal" },
      cell: (info) => info.row.original.product_name ?? REMOVED_PRODUCT_LABEL,
    }),
    helper.display({
      id: "gross",
      header: "Valor da compra",
      meta: { align: "right", className: "max-lg:hidden" },
      cell: (info) => <Money value={info.row.original.gross_value} />,
    }),
    helper.display({
      id: "tax",
      header: "Imposto",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => withholdingLabel(info.row.original.tax_name, info.row.original.rate),
    }),
    helper.display({
      id: "amount",
      header: "Retido",
      meta: { align: "right" },
      cell: (info) => <Money value={info.row.original.amount} />,
    }),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => (
        <span className="flex flex-col items-start gap-2">
          <StatusCell row={info.row.original} />
          <span className="lg:hidden">
            <MonthGuide
              row={info.row.original}
              notice={noticeOf(info.row.original)}
              today={today}
              split={isSplit(info.row.original)}
            />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "title",
      header: WITHHOLDINGS_TEXTS.monthColumn,
      meta: { className: "max-lg:hidden" },
      cell: (info) => (
        <MonthGuide
          row={info.row.original}
          notice={noticeOf(info.row.original)}
          today={today}
          split={isSplit(info.row.original)}
        />
      ),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const data = withholdings.data;
  const total = data?.meta.total;
  const totals = data?.meta.totals ?? [];
  const reverted = totals.some((line) => line.reverted > 0);
  const pendingMonths = [...new Set((data?.data ?? []).flatMap((row) => noticeOf(row)?.movesTo ?? []))];
  const status =
    announce && data && !withholdings.isFetching && total !== undefined ? withholdingCountText(total) : "";

  const empty = otherFiltered ? (
    <FilteredEmpty description={WITHHOLDINGS_TEXTS.filteredText} onClear={clearAll} />
  ) : (
    <EmptyState
      icon={Percent}
      title={WITHHOLDINGS_TEXTS.emptyTitle}
      description={WITHHOLDINGS_TEXTS.emptyText}
      action={
        canReadTaxes ? (
          <Button asChild variant="outline">
            <Link href={WITHHOLDING_PATHS.taxes}>{WITHHOLDINGS_TEXTS.seeTaxes}</Link>
          </Button>
        ) : null
      }
    />
  );

  return (
    <div className="flex min-w-0 flex-col">
      <PageHeader title={WITHHOLDINGS_TEXTS.title} description={WITHHOLDINGS_TEXTS.description} />
      <WithholdingsNav />
      <WaitingForNote />
      <p role="status" className="sr-only">
        {status}
      </p>
      <div className="mb-4 flex min-w-0 flex-col gap-3">{filterArea}</div>
      {canReadTitles && filters.por !== "compra" ? (
        <PeriodGuides
          params={{ from, to, ...ofTax }}
          listFiltered={filters.produtor !== null || filters.situacao !== null}
        />
      ) : null}
      {withholdings.isPending && !data ? <TotalsSkeleton /> : <TotalsBlock totals={totals} isDesktop={isDesktop} />}
      <DataTable<WithheldAmount>
        caption={WITHHOLDINGS_TEXTS.caption}
        columns={columns}
        data={data?.data}
        total={total}
        getRowId={(row) => `${row.purchase_id}-${row.tax_id}-${row.title_id}`}
        isPending={withholdings.isPending}
        isFetching={withholdings.isFetching}
        error={withholdings.error}
        onRetry={() => void withholdings.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(row) => (
          <div className="flex min-w-0 flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <TextLink href={purchasePath(row.purchase_id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {producerName(row)}
              </TextLink>
              <RowActions label={menuLabel(row)} actions={actions(row)} />
            </div>
            <span className="text-sm text-muted-foreground">
              <DateTime value={row.purchased_on} format="date" />
            </span>
            <span className="text-sm wrap-anywhere">{row.product_name ?? REMOVED_PRODUCT_LABEL}</span>
            <span className="text-sm tabular-nums">
              {"Compra de "}
              <Money value={row.gross_value} />
            </span>
            <span className="text-sm wrap-anywhere">{withholdingLabel(row.tax_name, row.rate)}</span>
            <span className="flex flex-wrap items-center gap-2 text-sm tabular-nums">
              {"Retido "}
              <Money value={row.amount} />
              <StatusCell row={row} />
            </span>
            <MonthGuide row={row} notice={noticeOf(row)} today={today} split={isSplit(row)} phone />
          </div>
        )}
      />
      <div className="mt-4 flex max-w-prose flex-col gap-1 text-sm text-muted-foreground">
        {reverted ? <p>{WITHHOLDINGS_TEXTS.revertedLine}</p> : null}
        {pendingMonths.map((month) => (
          <p key={month}>{pendingLine(month)}</p>
        ))}
        <p>{WITHHOLDINGS_TEXTS.canceledLine}</p>
        <p>{WITHHOLDINGS_TEXTS.categoryLine}</p>
      </div>
    </div>
  );
}

function TaxesRedirect() {
  const router = useRouter();

  useEffect(() => {
    router.replace(WITHHOLDING_PATHS.taxes);
  }, [router]);

  return <LoadingState />;
}

export function WithholdingsPage() {
  const canRead = useCan("purchase:read");
  const canReadTaxes = useCan("withholding_tax:read");
  if (canRead) return <WithholdingsList />;
  return canReadTaxes ? <TaxesRedirect /> : <ForbiddenState />;
}
