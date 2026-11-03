"use client";

import { Percent } from "lucide-react";
import { parseAsStringLiteral } from "nuqs";
import { useState, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { FilterField } from "@/components/shared/filter-field";
import { useCan } from "@/lib/account/active-company-context";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { useListFilters } from "@/lib/list-params";
import { formatPercent } from "@/lib/percent";
import { cn } from "@/lib/utils";

import { WITHHOLDING_TAX_PAGE_SIZE, useWithholdingTaxes, type WithholdingTax } from "../api/withholdings";
import { REMOVED_PARTNER_LABEL } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { WITHHOLDING_PATHS, partnerPath, taxWithholdingsPath, withholdingTaxPath } from "../lib/paths";
import { withholdingTaxCountText } from "../lib/withholdings";
import { TaxActiveBadge, WithholdingDefaultBadge } from "./finance-badges";
import { CreateLink, FilteredEmpty, ListCount } from "@/components/shared/list-parts";
import { RowActions, type RowAction } from "./row-actions";
import { TextLink } from "@/components/shared/text-link";
import { RemoveWithholdingTaxDialog, ToggleWithholdingTaxDialog, type TaxTarget } from "./withholding-tax-dialogs";
import { WithholdingsNav } from "./withholdings-nav";

export const WITHHOLDING_TAXES_TEXTS = {
  title: "Impostos retidos",
  description: "Os impostos que a companhia retém do produtor nas compras de grão e paga ao governo.",
  create: "Novo imposto",
  caption: "Lista de impostos retidos",
  emptyTitle: "Nenhum imposto cadastrado",
  emptyText:
    "Cadastre os impostos que a companhia retém do produtor, como o Funrural, com o percentual de cada um. As compras de grão passam a descontar o que for retido.",
  emptyAction: "Cadastrar imposto",
  filteredText: "Nenhum imposto corresponde à situação escolhida.",
};

const STATUSES = ["true", "false"] as const;

const STATUS_OPTIONS = [
  { value: "true", label: "Ativos" },
  { value: "false", label: "Inativos" },
] as const;

const taxFilters = { ativo: parseAsStringLiteral(STATUSES) };

type FilterValues = { ativo: (typeof STATUSES)[number] | null };

export function dueDayText(day: number): string {
  return `dia ${day}`;
}

export function dueDayTitle(day: number): string {
  return `Vence no dia ${day} do mês seguinte ao das compras.`;
}

function Muted({ tax, children, className }: { tax: WithholdingTax; children: ReactNode; className?: string }) {
  return <span className={cn(!tax.active && "text-muted-foreground", className)}>{children}</span>;
}

function PayeeValue({ tax }: { tax: WithholdingTax }) {
  const canRead = useCan("partner:read");
  if (tax.payee_name === null) return <>{REMOVED_PARTNER_LABEL}</>;
  if (!canRead) return <>{tax.payee_name}</>;
  return (
    <TextLink href={partnerPath(tax.payee_id)} className="wrap-anywhere">
      {tax.payee_name}
    </TextLink>
  );
}

function useTaxActions() {
  const canUpdate = useCan("withholding_tax:update");
  const canDelete = useCan("withholding_tax:delete");
  const canSeeWithholdings = useCan("purchase:read");
  return (tax: WithholdingTax, handlers: { toggle: () => void; remove: () => void }): RowAction[] => [
    { kind: "link", label: canUpdate ? "Editar" : "Ver", href: withholdingTaxPath(tax.id) },
    ...(canSeeWithholdings ? [{ kind: "link" as const, label: "Ver as retenções", href: taxWithholdingsPath(tax.id) }] : []),
    ...(canUpdate
      ? [{ kind: "select" as const, label: tax.active ? "Desativar" : "Ativar", onSelect: handlers.toggle }]
      : []),
    ...(canDelete ? [{ kind: "destructive" as const, label: "Remover", onSelect: handlers.remove }] : []),
  ];
}

function WithholdingTaxesList() {
  const canCreate = useCan("withholding_tax:create");
  const { filters, setFilters, clearFilters, isFiltered, activeKeys } = useListFilters(taxFilters);
  const taxes = useWithholdingTaxes({
    page: 1,
    per_page: WITHHOLDING_TAX_PAGE_SIZE,
    ...(filters.ativo ? { active: filters.ativo === "true" } : {}),
  });
  const actionsFor = useTaxActions();
  const [toggling, setToggling] = useState<TaxTarget | null>(null);
  const [toggleOpen, setToggleOpen] = useState(false);
  const [removing, setRemoving] = useState<TaxTarget | null>(null);
  const [removeOpen, setRemoveOpen] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isForbidden(taxes.error)) return <ForbiddenState />;

  const createLink = canCreate ? <CreateLink href={WITHHOLDING_PATHS.newTax}>{WITHHOLDING_TAXES_TEXTS.create}</CreateLink> : null;
  const menuLabel = (tax: WithholdingTax) => `Ações do imposto ${tax.name}`;
  const targetOf = (tax: WithholdingTax): TaxTarget => ({ id: tax.id, name: tax.name, active: tax.active });
  const actions = (tax: WithholdingTax) =>
    actionsFor(tax, {
      toggle: () => {
        setToggling(targetOf(tax));
        setToggleOpen(true);
      },
      remove: () => {
        setRemoved(false);
        setRemoving(targetOf(tax));
        setRemoveOpen(true);
      },
    });

  const helper = createDataTableColumnHelper<WithholdingTax>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Imposto",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <TextLink href={withholdingTaxPath(info.row.original.id)} className="wrap-anywhere">
          {info.row.original.name}
        </TextLink>
      ),
    }),
    helper.display({
      id: "rate",
      header: "Percentual",
      meta: { align: "right" },
      cell: (info) => <Muted tax={info.row.original}>{formatPercent(info.row.original.rate)}</Muted>,
    }),
    helper.display({
      id: "default",
      header: "Nas compras novas",
      cell: (info) => <WithholdingDefaultBadge withheld={info.row.original.withheld_by_default} />,
    }),
    helper.display({
      id: "payee",
      header: "Pago a",
      meta: { className: "whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <Muted tax={info.row.original}>
          <PayeeValue tax={info.row.original} />
        </Muted>
      ),
    }),
    helper.display({
      id: "due",
      header: "Vence",
      meta: { align: "right" },
      cell: (info) => (
        <Muted tax={info.row.original}>
          <span title={dueDayTitle(info.row.original.due_day)}>{dueDayText(info.row.original.due_day)}</span>
        </Muted>
      ),
    }),
    helper.display({
      id: "status",
      header: "Situação",
      cell: (info) => <TaxActiveBadge active={info.row.original.active} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions label={menuLabel(info.row.original)} actions={actions(info.row.original)} />,
    }),
  ]);

  const total = taxes.data?.meta.total;
  const empty = isFiltered ? (
    <FilteredEmpty description={WITHHOLDING_TAXES_TEXTS.filteredText} onClear={clearFilters} />
  ) : (
    <EmptyState
      icon={Percent}
      title={WITHHOLDING_TAXES_TEXTS.emptyTitle}
      description={WITHHOLDING_TAXES_TEXTS.emptyText}
      action={
        canCreate ? <CreateLink href={WITHHOLDING_PATHS.newTax}>{WITHHOLDING_TAXES_TEXTS.emptyAction}</CreateLink> : null
      }
    />
  );

  return (
    <div className="flex min-w-0 flex-col">
      <PageHeader
        title={WITHHOLDING_TAXES_TEXTS.title}
        count={<ListCount text={total === undefined ? null : withholdingTaxCountText(total)} />}
        description={WITHHOLDING_TAXES_TEXTS.description}
        primaryAction={createLink}
      />
      <WithholdingsNav />
      <div className="mb-4">
        <FilterBar<FilterValues>
          values={{ ativo: filters.ativo }}
          onChange={(values) => setFilters(values)}
          renderFilters={(values, change) => (
            <FilterField kind="select">
              <FilterSelect
                label="Situação"
                options={STATUS_OPTIONS}
                value={values.ativo}
                onChange={(next) => change({ ativo: STATUSES.find((status) => status === next) ?? null })}
              />
            </FilterField>
          )}
          filterCount={1}
          activeCount={activeKeys.length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      {taxes.isPending && !taxes.data ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : (
        <DataTable<WithholdingTax>
          caption={WITHHOLDING_TAXES_TEXTS.caption}
          columns={columns}
          data={taxes.data?.data}
          total={total}
          getRowId={(tax) => tax.id}
          isPending={taxes.isPending}
          isFetching={taxes.isFetching}
          error={taxes.error}
          onRetry={() => void taxes.refetch()}
          empty={empty}
          mobileRow={(tax) => (
            <div className="flex items-start justify-between gap-3">
              <div className={cn("flex min-w-0 flex-col gap-1", !tax.active && "text-muted-foreground")}>
                <TextLink href={withholdingTaxPath(tax.id)} className="min-h-11 pt-2.5 font-medium wrap-anywhere">
                  {tax.name}
                </TextLink>
                <span className="text-sm wrap-anywhere">
                  {`${formatPercent(tax.rate)} · ${tax.payee_name ?? REMOVED_PARTNER_LABEL}`}
                </span>
                <span className="text-sm">
                  {tax.withheld_by_default ? "Retido nas compras novas" : "Não retido nas compras novas"}
                </span>
                <span className="flex flex-wrap items-center gap-2 text-sm">
                  {`Vence no dia ${tax.due_day}`}
                  <TaxActiveBadge active={tax.active} />
                </span>
              </div>
              <RowActions label={menuLabel(tax)} actions={actions(tax)} />
            </div>
          )}
        />
      )}
      <ToggleWithholdingTaxDialog target={toggling} open={toggleOpen} onOpenChange={setToggleOpen} />
      <RemoveWithholdingTaxDialog
        target={removing}
        open={removeOpen}
        onOpenChange={setRemoveOpen}
        onRemoved={() => setRemoved(true)}
        onGone={() => void taxes.refetch()}
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}

export function WithholdingTaxesPage() {
  const canRead = useCan("withholding_tax:read");
  return canRead ? <WithholdingTaxesList /> : <ForbiddenState />;
}
