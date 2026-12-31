"use client";

import { useQuery } from "@tanstack/react-query";
import { SearchX, SprayCan } from "lucide-react";
import { parseAsString, parseAsStringLiteral, useQueryStates } from "nuqs";
import Link from "next/link";
import { useState } from "react";

import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { AttentionButton, AttentionStrip } from "@/components/shared/attention-strip";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import type { FilterChip } from "@/components/shared/filter-chips";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { HarvestSelect } from "@/components/shared/harvest-select";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { Spinner } from "@/components/ui/spinner";
import { useCan, useCanAll } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { periodChipValue, phoneChips } from "@/lib/filter-chip-sources";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { periodDateParams, todayInBrasilia, usePeriodParams, type PeriodValue } from "@/lib/period";
import { REGISTER_APPLICATION } from "@/lib/permissions";
import { useHarvestChipName } from "@/lib/record-chip-names";
import { productQueryOptions } from "@/lib/records/products";

import { useApplications, useRejectedCount, type Application } from "../api/applications";
import { useFieldOptions, usePropertyOptions } from "../api/fields";
import type { ApplicationListParams } from "../api/keys";
import {
  APPLICATION_STATUSES,
  APPLICATION_STATUS_LABELS,
  OPERATION_LABELS,
  applicationCountText,
  isWaitingStatus,
  rejectedCountText,
  statusOf,
  type ApplicationListStatus,
} from "../lib/labels";
import { ALL_HARVESTS, PropertyFilter, useDefaultHarvest } from "./farm-filters";
import { FieldCombobox } from "@/components/shared/field-combobox";
import { FARMING_PATHS, applicationPath, historyPath, plantingPath } from "../lib/paths";
import {
  APPLICATION_TEXTS,
  ApplicationStatusBadge,
  CancelApplicationDialog,
  fieldNameOf,
  hasCost,
  harvestNameOf,
  productsText,
  useResend,
  whenText,
} from "./application-parts";

export const APPLICATIONS_TEXTS = {
  title: "Aplicações",
  description:
    "O que foi aplicado em cada talhão e quando. Os produtos saem do estoque da fazenda e o custo vai para o talhão.",
  create: "Registrar aplicação",
  caption: "Lista de aplicações",
  attention: "Aplicações que precisam de você",
  seeRejected: "Ver aplicações",
  emptyTitle: "Nenhuma aplicação registrada",
  emptyText:
    "Registre o que foi aplicado em cada talhão. Os produtos saem do estoque da fazenda e o custo vai para o talhão.",
  filteredTitle: "Nada encontrado",
  filteredText:
    "Nenhuma aplicação corresponde aos filtros escolhidos. Confira a safra, o talhão e o período, ou limpe os filtros.",
  clear: "Limpar filtros",
  allHarvests: "Todas as safras",
};

const LOADING_NAME = "…";
const NOT_FOUND_NAME = "não encontrado";

function nameOf(name: string | undefined, pending: boolean): string {
  return name ?? (pending ? LOADING_NAME : NOT_FOUND_NAME);
}

const STATUS_OPTIONS = APPLICATION_STATUSES.map((value) => ({ value, label: APPLICATION_STATUS_LABELS[value] }));

const applicationFilters = {
  safra: parseAsString,
  talhao: parseAsString,
  propriedade: parseAsString,
  produto: parseAsString,
  situacao: parseAsStringLiteral(APPLICATION_STATUSES),
};

const periodKeys = { periodo: parseAsString, de: parseAsString, ate: parseAsString };

type FilterValues = {
  period: PeriodValue;
  safra: string | null;
  talhao: string | null;
  propriedade: string | null;
  produto: string | null;
  situacao: ApplicationListStatus | null;
};

function useMoreChips(
  filters: { talhao: string | null; propriedade: string | null; produto: string | null },
  clear: (patch: { talhao?: null; propriedade?: null; produto?: null }) => void,
): FilterChip[] {
  const canReadFields = useCan("field:read");
  const canReadProducts = useCan("product:read");
  const fields = useFieldOptions(canReadFields && filters.talhao !== null);
  const properties = usePropertyOptions(canReadFields && filters.propriedade !== null);
  const product = useQuery({
    ...productQueryOptions(filters.produto ?? ""),
    enabled: filters.produto !== null && canReadProducts,
  });
  const chips: FilterChip[] = [];
  if (filters.talhao) {
    const name = fields.data?.data.find((field) => field.id === filters.talhao)?.name;
    chips.push({ key: "talhao", label: "Talhão", value: nameOf(name, fields.isPending && canReadFields), onRemove: () => clear({ talhao: null }) });
  }
  if (filters.propriedade) {
    const name = properties.data?.data.find((property) => property.id === filters.propriedade)?.name;
    chips.push({
      key: "propriedade",
      label: "Propriedade",
      value: nameOf(name, properties.isPending && canReadFields),
      onRemove: () => clear({ propriedade: null }),
    });
  }
  if (filters.produto) {
    chips.push({
      key: "produto",
      label: "Produto",
      value: nameOf(product.data?.name, product.isPending && canReadProducts),
      onRemove: () => clear({ produto: null }),
    });
  }
  return chips;
}

function useApplicationActions(onCancel: (application: Application) => void, onResend: (id: string) => void) {
  const canCreate = useCan("field_application:create");
  const canDelete = useCan("field_application:delete");
  const canSeeField = useCan("field:read");
  const canSeeHistory = useCan("change_record:read");
  return (application: Application): MenuEntry[] => {
    const status = statusOf(application);
    const waiting = isWaitingStatus(status);
    return [
      { kind: "link", label: "Ver aplicação", href: applicationPath(application.id) },
      ...(canCreate && status === "rejected"
        ? [{ kind: "action" as const, label: "Lançar de novo", onSelect: () => onResend(application.id) }]
        : []),
      ...(canDelete && (status === "posted" || status === "rejected" || waiting)
        ? [
            {
              kind: "action" as const,
              label: APPLICATION_TEXTS.cancel,
              onSelect: () => onCancel(application),
              disabledReason: waiting ? APPLICATION_TEXTS.awaitingHint : null,
            },
          ]
        : []),
      ...(canSeeField
        ? [{ kind: "link" as const, label: "Ver o talhão na safra", href: plantingPath(application.planting_id) }]
        : []),
      ...(canSeeHistory
        ? [{ kind: "link" as const, label: "Ver histórico", href: historyPath("application", application.id) }]
        : []),
    ];
  };
}

function ApplicationCell({ application }: { application: Application }) {
  const second = [application.property_name, application.operation ? OPERATION_LABELS[application.operation] : null]
    .filter(Boolean)
    .join(" · ");
  return (
    <span className="flex flex-col">
      <TextLink href={applicationPath(application.id)} className="wrap-anywhere">
        <span className={application.field_name === null ? "text-muted-foreground" : undefined}>
          {fieldNameOf(application)}
        </span>
        {" · "}
        <span className={application.harvest_name === null ? "text-muted-foreground" : undefined}>
          {harvestNameOf(application)}
        </span>
      </TextLink>
      {second ? <span className="text-sm text-muted-foreground">{second}</span> : null}
      <span className="text-sm lg:hidden">{productsText(application)}</span>
    </span>
  );
}

function ApplicationCost({ application }: { application: Application }) {
  return (
    <Money
      value={hasCost(application) ? application.cost : null}
      emptyText={APPLICATION_TEXTS.noCost}
      className={statusOf(application) === "canceled" ? "text-muted-foreground" : undefined}
    />
  );
}

function ApplicationsList() {
  const canApply = useCanAll(REGISTER_APPLICATION);
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(applicationFilters);
  const [, setPeriodKeys] = useQueryStates(periodKeys);
  const period = usePeriodParams({ defaultPreset: "todos", allowAll: true });
  const [today] = useState(() => todayInBrasilia());
  const defaultHarvest = useDefaultHarvest(today, filters.safra);
  const [canceling, setCanceling] = useState<Application | null>(null);
  const harvestId = filters.safra === ALL_HARVESTS ? null : (filters.safra ?? defaultHarvest.id);
  const range = periodDateParams(period.value, today);
  const params: ApplicationListParams = {
    ...pagination.apiParams,
    ...(range.from ? { started_from: range.from } : {}),
    ...(range.to ? { started_to: range.to } : {}),
    ...(harvestId ? { harvest_id: harvestId } : {}),
    ...(filters.talhao ? { field_id: filters.talhao } : {}),
    ...(filters.propriedade ? { property_id: filters.propriedade } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
    ...(filters.situacao ? { stock_status: filters.situacao } : {}),
  };
  const applications = useApplications(params, defaultHarvest.ready);
  const moreChips = useMoreChips(filters, (patch) => setFilters(patch));
  const harvestName = useHarvestChipName(filters.safra === ALL_HARVESTS ? null : filters.safra);
  const rejected = useRejectedCount();
  const resend = useResend(() => void applications.refetch());
  const actionsFor = useApplicationActions(setCanceling, (id) => void resend.run(id));

  if (isApiError(applications.error) && applications.error.status === 403) return <ForbiddenState />;

  const periodChanged = period.value.preset !== "todos";
  const isFiltered = activeKeys.length > 0 || periodChanged;
  const clearAll = () => {
    clearFilters();
    void setPeriodKeys(null);
  };
  const showRejected = () => {
    setFilters({ situacao: "rejected", safra: ALL_HARVESTS, talhao: null, propriedade: null, produto: null });
    void setPeriodKeys(null);
  };

  const rejectedTotal = rejected.data?.meta.total ?? 0;
  const strip =
    rejectedTotal > 0 && filters.situacao !== "rejected"
      ? [
          {
            id: "rejected",
            text: rejectedCountText(rejectedTotal),
            actions: <AttentionButton onClick={showRejected}>{APPLICATIONS_TEXTS.seeRejected}</AttentionButton>,
          },
        ]
      : [];

  const createLink = canApply ? (
    <Button asChild className="max-sm:w-full">
      <Link href={FARMING_PATHS.newApplication}>{APPLICATIONS_TEXTS.create}</Link>
    </Button>
  ) : null;

  const menuLabel = (application: Application) =>
    `Ações da aplicação de ${whenText({ started_on: application.started_on, ended_on: null })} no ${fieldNameOf(application)}`;
  const rowActions = (application: Application) =>
    resend.pendingId === application.id ? (
      <span className="inline-flex size-9 items-center justify-center max-md:size-11">
        <Spinner aria-label="Lançando…" />
      </span>
    ) : (
      <ActionsMenu label={menuLabel(application)} entries={actionsFor(application)} />
    );

  const helper = createDataTableColumnHelper<Application>();
  const columns = helper.columns([
    helper.display({
      id: "application",
      header: "Aplicação",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => <ApplicationCell application={info.row.original} />,
    }),
    helper.display({
      id: "when",
      header: "Quando",
      meta: { align: "right" },
      cell: (info) => <span className="tabular-nums">{whenText(info.row.original)}</span>,
    }),
    helper.display({
      id: "products",
      header: "Produtos",
      meta: { className: "whitespace-normal wrap-anywhere max-lg:hidden" },
      cell: (info) => productsText(info.row.original),
    }),
    helper.display({
      id: "cost",
      header: "Custo",
      meta: { align: "right" },
      cell: (info) => <ApplicationCost application={info.row.original} />,
    }),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => <ApplicationStatusBadge status={info.row.original.stock_status} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => rowActions(info.row.original),
    }),
  ]);

  const total = applications.data?.meta.total;
  const empty = isFiltered ? (
    <EmptyState
      icon={SearchX}
      title={APPLICATIONS_TEXTS.filteredTitle}
      description={APPLICATIONS_TEXTS.filteredText}
      action={
        <Button type="button" variant="outline" onClick={clearAll}>
          {APPLICATIONS_TEXTS.clear}
        </Button>
      }
    />
  ) : (
    <EmptyState
      icon={SprayCan}
      title={APPLICATIONS_TEXTS.emptyTitle}
      description={APPLICATIONS_TEXTS.emptyText}
      action={createLink}
    />
  );

  const values: FilterValues = {
    period: period.value,
    safra: filters.safra,
    talhao: filters.talhao,
    propriedade: filters.propriedade,
    produto: filters.produto,
    situacao: filters.situacao,
  };
  const apply = ({ period: nextPeriod, ...rest }: FilterValues) => {
    setFilters(rest);
    if (nextPeriod !== period.value) period.setValue(nextPeriod);
  };

  const moreActive = [filters.talhao, filters.propriedade, filters.produto].filter(Boolean).length;
  const filterArea = (
    <FilterBar<FilterValues>
      values={values}
      onChange={apply}
      renderFilters={(draft, change) => (
        <>
          <FilterField kind="period">
            <PeriodFilter value={draft.period} allowAll onChange={(next) => change({ period: next })} />
          </FilterField>
          <FilterField kind="select">
            <HarvestSelect
              variant="filter"
              label="Safra"
              allOptionLabel={APPLICATIONS_TEXTS.allHarvests}
              allLabel={APPLICATIONS_TEXTS.allHarvests}
              value={draft.safra === ALL_HARVESTS ? null : (draft.safra ?? defaultHarvest.id)}
              active={draft.safra !== null && draft.safra !== ALL_HARVESTS}
              onChange={(next) =>
                change({ safra: next === null ? ALL_HARVESTS : next === defaultHarvest.id ? null : next })
              }
            />
          </FilterField>
          <FilterField kind="select">
            <FilterSelect
              label="Situação"
              allLabel="Todas"
              options={STATUS_OPTIONS}
              value={draft.situacao}
              onChange={(next) => change({ situacao: APPLICATION_STATUSES.find((each) => each === next) ?? null })}
            />
          </FilterField>
        </>
      )}
      renderMore={(draft, change) => (
        <>
          <FilterField kind="combobox">
            <FieldCombobox variant="filter" value={draft.talhao} onChange={(talhao) => change({ talhao })} />
          </FilterField>
          <FilterField kind="select">
            <PropertyFilter value={draft.propriedade} onChange={(propriedade) => change({ propriedade })} />
          </FilterField>
          <FilterField kind="combobox">
            <ProductCombobox
              variant="filter"
              label="Produto"
              allOptionLabel="Todos os produtos"
              value={draft.produto}
              onChange={(produto) => change({ produto })}
            />
          </FilterField>
        </>
      )}
      moreActiveCount={moreActive}
      chips={[
        ...phoneChips([
          {
            key: "periodo",
            label: "Período",
            value: periodChanged ? periodChipValue(period.value) : null,
            onRemove: () => period.setValue({ preset: "todos", from: null, to: null }),
          },
          {
            key: "safra",
            label: "Safra",
            value: filters.safra === ALL_HARVESTS ? APPLICATIONS_TEXTS.allHarvests : harvestName,
            onRemove: () => setFilters({ safra: null }),
          },
          {
            key: "situacao",
            label: "Situação",
            value: filters.situacao ? APPLICATION_STATUS_LABELS[filters.situacao] : null,
            onRemove: () => setFilters({ situacao: null }),
          },
        ]),
        ...moreChips,
      ]}
      filterCount={6}
      activeCount={activeKeys.length + (periodChanged ? 1 : 0)}
      isFiltered={isFiltered}
      onClear={clearAll}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={APPLICATIONS_TEXTS.title}
        count={<span aria-live="polite">{total === undefined ? null : applicationCountText(total)}</span>}
        description={APPLICATIONS_TEXTS.description}
        primaryAction={createLink}
      />
      <AttentionStrip title={APPLICATIONS_TEXTS.attention} lines={strip} className="mb-4" />
      <div className="mb-4">{filterArea}</div>
      <DataTable<Application>
        caption={APPLICATIONS_TEXTS.caption}
        columns={columns}
        data={applications.data?.data}
        total={total}
        getRowId={(application) => application.id}
        isPending={applications.isPending || rejected.isPending}
        isFetching={applications.isFetching}
        error={applications.error}
        onRetry={() => void applications.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(application) => (
          <div className="flex flex-col gap-1">
            <div className="flex items-start justify-between gap-3">
              <TextLink href={applicationPath(application.id)} className="min-h-11 min-w-0 pt-2.5 wrap-anywhere">
                {`${fieldNameOf(application)} · ${harvestNameOf(application)}`}
              </TextLink>
              {rowActions(application)}
            </div>
            {application.operation || application.property_name ? (
              <span className="text-sm text-muted-foreground">
                {[application.operation ? OPERATION_LABELS[application.operation] : null, application.property_name]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
            ) : null}
            <span className="text-sm tabular-nums">{whenText(application)}</span>
            <span className="text-sm wrap-anywhere">{productsText(application)}</span>
            <span className="text-sm">
              <ApplicationCost application={application} />
            </span>
            <span>
              <ApplicationStatusBadge status={application.stock_status} />
            </span>
          </div>
        )}
      />
      <CancelApplicationDialog
        application={canceling}
        onClose={() => setCanceling(null)}
        onCanceled={() => void applications.refetch()}
        onCloseAutoFocus={(event) => {
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function ApplicationsPage() {
  const canRead = useCan("field_application:read");
  return canRead ? <ApplicationsList /> : <ForbiddenState />;
}
