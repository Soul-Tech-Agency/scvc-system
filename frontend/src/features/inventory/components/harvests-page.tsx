"use client";

import { CircleDot, Sprout, TriangleAlert } from "lucide-react";
import { createParser, parseAsString } from "nuqs";
import { useId, useState } from "react";

import {
  DataTable,
  createDataTableColumnHelper,
} from "@/components/shared/data-table";
import { DateInput } from "@/components/shared/date-input";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar, useFilterOnPaper } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { EmptyValue } from "@/components/shared/formatted-values";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { FieldErrorMessage } from "@/components/shared/form-field";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { Field, FieldLabel } from "@/components/ui/field";
import { useActiveCompany, useCan, useIsOwner } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { DATE_MESSAGES } from "@/lib/form-schemas";
import { formatCalendarDate, formatCalendarPeriod } from "@/lib/formatters";
import { useListFilters, usePaginationParams } from "@/lib/list-params";
import { todayInBrasilia } from "@/lib/period";
import { cropLabel } from "@/lib/product-categories";
import { OUTDATED_CLOSING } from "@/lib/records/harvest-closings";
import type { Harvest, HarvestListParams } from "@/lib/records/harvests";
import { isCalendarDate } from "@/lib/validators";

import { useCanReadHarvestClosings, useHarvestClosingLinks, type HarvestClosingLinks } from "../api/harvest-closings";
import { useHarvests } from "../api/harvests";
import { harvestCountText, harvestSeasonText } from "../lib/labels";
import { OLD_EXITS_PATH, OLD_EXITS_TITLE } from "../lib/old-exits";
import { isForbidden } from "../lib/page-errors";
import { isInProgress } from "../lib/stock-math";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { HARVEST_CLOSING_ENTRY_TEXTS } from "./harvest-closing-notice";
import { HarvestClosingsList } from "./harvest-closings-list";
import { RemoveHarvestDialog } from "./remove-dialogs";
import { RowActions, type RowAction } from "./row-actions";
import { CropFilter } from "./stock-filters";
import { TextLink } from "@/components/shared/text-link";

const IN_PROGRESS = "Em andamento";

const parseAsCalendarDate = createParser({
  parse: (value: string) => (isCalendarDate(value) ? value : null),
  serialize: (value: string) => value,
});

const harvestFilters = {
  cultura: parseAsString,
  vigente_em: parseAsCalendarDate,
};

type FilterValues = { cultura: string | null; vigente_em: string | null };

function InProgressBadge() {
  return <StatusBadge variant="success" icon={CircleDot} label={IN_PROGRESS} />;
}

function OutdatedBadge() {
  return (
    <StatusBadge variant="warning" icon={TriangleAlert} label={OUTDATED_CLOSING.label} title={OUTDATED_CLOSING.title} />
  );
}

function DateFilter({
  value,
  onChange,
}: {
  value: string | null;
  onChange: (value: string | null) => void;
}) {
  const id = useId();
  const [text, setText] = useState(value ?? "");
  const [synced, setSynced] = useState(value);
  const [invalid, setInvalid] = useState(false);
  useFilterOnPaper("Vigente em", value ? formatCalendarDate(value) : null);

  if (value !== synced) {
    setSynced(value);
    setText(value ?? "");
    setInvalid(false);
  }

  const change = (next: string) => {
    setText(next);
    if (next === "") {
      setInvalid(false);
      onChange(null);
    } else if (isCalendarDate(next)) {
      setInvalid(false);
      onChange(next);
    }
  };

  return (
    <Field data-invalid={invalid || undefined} className="w-full md:w-auto md:flex-row md:items-center md:gap-2">
      <FieldLabel htmlFor={id} className="shrink-0">
        Vigente em
      </FieldLabel>
      <div className="flex flex-col gap-1">
        <DateInput
          id={id}
          value={text}
          onChange={change}
          onBlur={() => setInvalid(text !== "" && !isCalendarDate(text))}
          aria-invalid={invalid || undefined}
          aria-describedby={invalid ? `${id}-error` : undefined}
          className="md:w-44"
        />
        {invalid ? <FieldErrorMessage id={`${id}-error`} message={DATE_MESSAGES.invalid} /> : null}
      </div>
    </Field>
  );
}

function useHarvestActions(closingLinks: (harvestId: string) => HarvestClosingLinks) {
  const canUpdate = useCan("harvest:update");
  const canSeeBalances = useCan("stock_balance:read");
  const canSeeMovements = useCan("movement:read");
  const canSeeContracts = useCan("contract:read");
  const canSeeHistory = useCan("change_record:read");
  const canDelete = useCan("harvest:delete");
  return (harvest: Harvest, onRemove: () => void): RowAction[] => {
    const { viewHref, closeHref } = closingLinks(harvest.id);
    return [
      { label: canUpdate ? "Editar" : "Ver", href: `/estoque/safras/${harvest.id}` },
      { label: "Ver custos", href: `/estoque/safras/${harvest.id}/custos` },
      ...(closeHref ? [{ label: HARVEST_CLOSING_ENTRY_TEXTS.close, href: closeHref }] : []),
      ...(viewHref ? [{ label: HARVEST_CLOSING_ENTRY_TEXTS.view, href: viewHref }] : []),
      ...(canSeeBalances ? [{ label: "Ver saldos", href: `/estoque/saldos?safra=${harvest.id}` }] : []),
      ...(canSeeMovements
        ? [{ label: "Ver movimentos", href: `/estoque/movimentos?safra=${harvest.id}` }]
        : []),
      ...(canSeeContracts
        ? [
            {
              label: "Ver contratos",
              href: `/comercial/contratos?safra=${harvest.id}&situacao=todos`,
            },
          ]
        : []),
      ...(canSeeHistory
        ? [
            {
              label: "Ver histórico",
              href: `/auditoria/alteracoes?entidade=harvest&registro=${harvest.id}`,
            },
          ]
        : []),
      ...(canDelete ? [{ label: "Remover", onSelect: onRemove, destructive: true as const }] : []),
    ];
  };
}

function HarvestsList() {
  const canCreate = useCan("harvest:create");
  const isOwner = useIsOwner();
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, isFiltered, activeKeys } =
    useListFilters(harvestFilters);
  const params: HarvestListParams = {
    ...pagination.apiParams,
    ...(filters.cultura ? { crop: filters.cultura } : {}),
    ...(filters.vigente_em ? { date: filters.vigente_em } : {}),
  };
  const harvests = useHarvests(params);
  const closingLinks = useHarvestClosingLinks();
  const actionsFor = useHarvestActions(closingLinks);
  const [today] = useState(() => todayInBrasilia());
  const [removing, setRemoving] = useState<Harvest | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(harvests.error)) return <ForbiddenState />;

  const askRemove = (harvest: Harvest) => {
    setRemoved(false);
    setRemoving(harvest);
    setConfirming(true);
  };

  const helper = createDataTableColumnHelper<Harvest>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <TextLink href={`/estoque/safras/${info.row.original.id}`}>
          {info.row.original.name}
        </TextLink>
      ),
    }),
    helper.display({
      id: "crop",
      header: "Cultura",
      cell: (info) => cropLabel(info.row.original.crop),
    }),
    helper.display({
      id: "season",
      header: "Tipo",
      cell: (info) => harvestSeasonText(info.row.original.season) ?? <EmptyValue />,
    }),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => (
        <span className="flex flex-wrap items-center gap-2">
          {isInProgress(info.row.original, today) ? <InProgressBadge /> : null}
          {closingLinks(info.row.original.id).outdated ? <OutdatedBadge /> : null}
        </span>
      ),
    }),
    helper.display({
      id: "starts",
      header: "Início",
      meta: { align: "right" },
      cell: (info) => formatCalendarDate(info.row.original.starts_on),
    }),
    helper.display({
      id: "ends",
      header: "Fim",
      meta: { align: "right" },
      cell: (info) => formatCalendarDate(info.row.original.ends_on),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <RowActions
          name={info.row.original.name}
          actions={actionsFor(info.row.original, () => askRemove(info.row.original))}
        />
      ),
    }),
  ]);

  const total = harvests.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty
      description="Nenhuma safra corresponde à cultura ou à data escolhida. Confira o que você escolheu ou limpe os filtros."
      onClear={clearFilters}
    />
  ) : (
    <EmptyState
      icon={Sprout}
      title="Nenhuma safra cadastrada"
      description="Cadastre cada safra da companhia, com a cultura e o período. O estoque de grãos é guardado por safra, e o custo dos insumos também."
      action={canCreate ? <CreateLink href="/estoque/safras/nova">Cadastrar safra</CreateLink> : null}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Safras"
        count={<ListCount text={total === undefined ? null : harvestCountText(total)} />}
        links={isOwner && isGrainMerchant ? [{ label: OLD_EXITS_TITLE, href: OLD_EXITS_PATH }] : []}
        primaryAction={
          canCreate ? <CreateLink href="/estoque/safras/nova">Nova safra</CreateLink> : null
        }
      />
      <div className="mb-4">
        <FilterBar<FilterValues>
          values={{ cultura: filters.cultura, vigente_em: filters.vigente_em }}
          onChange={(values) => setFilters(values)}
          renderFilters={(values, change) => (
            <>
              <FilterField kind="combobox">
                <CropFilter value={values.cultura} onChange={(cultura) => change({ cultura })} />
              </FilterField>
              <FilterField kind="period">
                <DateFilter value={values.vigente_em} onChange={(vigente_em) => change({ vigente_em })} />
              </FilterField>
            </>
          )}
          filterCount={2}
          activeCount={activeKeys.length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      {harvests.isPending && !harvests.data ? (
        <LoadingState rows={6} />
      ) : (
        <DataTable<Harvest>
          caption="Lista de safras"
          columns={columns}
          data={harvests.data?.data}
          total={total}
          getRowId={(harvest) => harvest.id}
          isPending={harvests.isPending}
          isFetching={harvests.isFetching}
          error={harvests.error}
          onRetry={() => void harvests.refetch()}
          empty={empty}
          pagination={{
            page: pagination.page,
            perPage: pagination.perPage,
            onPageChange: pagination.setPage,
            onPerPageChange: pagination.setPerPage,
          }}
          mobileRow={(harvest) => (
            <div className="flex items-start justify-between gap-3">
              <div className="flex min-w-0 flex-col gap-1">
                <span className="flex flex-wrap items-center gap-2">
                  <TextLink href={`/estoque/safras/${harvest.id}`}>{harvest.name}</TextLink>
                  {isInProgress(harvest, today) ? <InProgressBadge /> : null}
                  {closingLinks(harvest.id).outdated ? <OutdatedBadge /> : null}
                </span>
                <span className="text-sm text-muted-foreground">
                  {[cropLabel(harvest.crop), harvestSeasonText(harvest.season)].filter(Boolean).join(" · ")}
                </span>
                <span className="text-sm text-muted-foreground tabular-nums">
                  {formatCalendarPeriod(harvest.starts_on, harvest.ends_on)}
                </span>
              </div>
              <RowActions name={harvest.name} actions={actionsFor(harvest, () => askRemove(harvest))} />
            </div>
          )}
        />
      )}
      <RemoveHarvestDialog
        target={removing}
        open={confirming}
        onOpenChange={setConfirming}
        onRemoved={() => setRemoved(true)}
        onGone={() => void harvests.refetch()}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function HarvestsPage() {
  const canRead = useCan("harvest:read");
  const canReadClosings = useCanReadHarvestClosings();
  if (canRead) return <HarvestsList />;
  return canReadClosings ? <HarvestClosingsList /> : <ForbiddenState />;
}
