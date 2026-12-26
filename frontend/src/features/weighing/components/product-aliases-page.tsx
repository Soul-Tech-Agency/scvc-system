"use client";

import { Link2, PackageX } from "lucide-react";
import { parseAsString, parseAsStringLiteral } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { ProductCombobox } from "@/components/shared/product-combobox";
import { SearchInput } from "@/components/shared/search-input";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { CHIP_NAME_LOADING, CHIP_NAME_UNKNOWN } from "@/lib/chip-name";
import { phoneChips } from "@/lib/filter-chip-sources";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { useProductChipName } from "@/lib/record-chip-names";

import { useProductAliases, type ProductAlias, type ProductAliasListParams } from "../api/aliases";
import { REMOVED_PRODUCT, TICKETS_PATH, auditHref, codeCountText, codesFoundText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import {
  CodesNav,
  InlineLinkButton,
  NameOnScale,
  PRODUCT_LINK_FILTER_VALUES,
  PRODUCT_LINK_OPTIONS,
  ProductLinkFilterSelect,
  ScaleFilter,
  type ProductLinkFilter,
  codeMenuLabel,
  productLinkParams,
  useScaleOptions,
} from "./codes-parts";
import {
  LinkAliasDialog,
  NO_STOCK_LABEL,
  NoStockDialog,
  UnlinkAliasDialog,
  productCodeOf,
  type ProductCode,
} from "./link-alias-dialog";
import { FilteredEmpty, FoundAnnouncement } from "@/components/shared/list-parts";
import { NotLinkedBadge } from "./ticket-badges";
import { TextLink } from "@/components/shared/text-link";

export const PRODUCTS_DESCRIPTION =
  "Cada produto cadastrado na balança tem um código. Vincule cada código ao produto do estoque. Dois códigos do mesmo produto são dois vínculos para o mesmo produto.";

const productFilters = {
  busca: searchParser,
  vinculado: parseAsStringLiteral(PRODUCT_LINK_FILTER_VALUES).withDefault("false"),
  balanca: parseAsString,
  produto: parseAsString,
};

type FilterValues = { vinculado: ProductLinkFilter; balanca: string | null; produto: string | null };

function LinkState({ alias }: { alias: ProductAlias }) {
  const canOpen = useCan("product:read");
  if (alias.no_stock) return <StatusBadge variant="outline" icon={PackageX} label={NO_STOCK_LABEL} />;
  if (alias.product_id === null) return <NotLinkedBadge blocking />;
  if (alias.product_name === null) return <span className="text-muted-foreground">{REMOVED_PRODUCT}</span>;
  return canOpen ? (
    <TextLink href={`/estoque/produtos/${alias.product_id}`}>{alias.product_name}</TextLink>
  ) : (
    <>{alias.product_name}</>
  );
}

type Action = { code: ProductCode; mode: "link" | "unlink" | "mark" | "unmark" };

function ProductsList() {
  const canUpdate = useCan("product_alias:update");
  const canSeeTickets = useCan("ticket:read");
  const canSeeHistory = useCan("change_record:read");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, activeKeys } = useListFilters(productFilters);
  const scales = useScaleOptions();
  const linkedName = useProductChipName(filters.produto);
  const scaleName = filters.balanca
    ? (scales.options.find((option) => option.value === filters.balanca)?.label ??
      (scales.pending ? CHIP_NAME_LOADING : CHIP_NAME_UNKNOWN))
    : null;
  const [action, setAction] = useState<Action | null>(null);
  const [open, setOpen] = useState(false);
  const [leftList, setLeftList] = useState(false);

  const params: ProductAliasListParams = {
    ...pagination.apiParams,
    ...productLinkParams(filters.vinculado),
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.balanca ? { scale_id: filters.balanca } : {}),
    ...(filters.produto ? { product_id: filters.produto } : {}),
  };
  const aliases = useProductAliases(params);

  if (isForbidden(aliases.error)) return <ForbiddenState />;

  const others = activeKeys.filter((key) => key !== "vinculado");
  const isFiltered = activeKeys.length > 0;
  const total = aliases.data?.meta.total;

  const start = (alias: ProductAlias, mode: Action["mode"]) => {
    setLeftList(false);
    setAction({ code: productCodeOf(alias), mode });
    setOpen(true);
  };

  const entriesFor = (alias: ProductAlias): MenuEntry[] => {
    const linked = alias.product_id !== null;
    return [
      ...(canUpdate && alias.no_stock
        ? [{ kind: "action" as const, label: "Desmarcar «não vai ao estoque»", onSelect: () => start(alias, "unmark") }]
        : []),
      ...(canUpdate && !alias.no_stock
        ? [
            {
              kind: "action" as const,
              label: linked ? "Trocar vínculo" : "Vincular",
              onSelect: () => start(alias, "link"),
            },
          ]
        : []),
      ...(canUpdate && linked
        ? [{ kind: "action" as const, label: "Desfazer vínculo", onSelect: () => start(alias, "unlink") }]
        : []),
      ...(canUpdate && !alias.no_stock
        ? [
            {
              kind: "action" as const,
              label: "Marcar «não vai ao estoque»",
              onSelect: () => start(alias, "mark"),
              disabledReason: linked ? "Desfaça o vínculo antes." : null,
            },
          ]
        : []),
      ...(canSeeTickets
        ? [
            {
              kind: "link" as const,
              label: "Ver tickets",
              href: `${TICKETS_PATH}?produto_balanca=${alias.id}&periodo=todos`,
            },
          ]
        : []),
      ...(canSeeHistory
        ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("product_alias", alias.id) }]
        : []),
    ];
  };

  const linkCell = (alias: ProductAlias, full?: boolean) => (
    <span className="flex flex-col items-start gap-1.5">
      <LinkState alias={alias} />
      {canUpdate && !alias.no_stock ? (
        <InlineLinkButton code={productCodeOf(alias)} onLink={() => start(alias, "link")} full={full} />
      ) : null}
    </span>
  );

  const helper = createDataTableColumnHelper<ProductAlias>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Na balança",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <NameOnScale
          name={info.row.original.name}
          code={info.row.original.external_id}
          extra={
            info.row.original.scale_name ? (
              <span className="text-sm text-muted-foreground lg:hidden">{info.row.original.scale_name}</span>
            ) : null
          }
        />
      ),
    }),
    helper.display({
      id: "scale",
      header: "Balança",
      meta: { className: "whitespace-normal max-lg:hidden" },
      cell: (info) => info.row.original.scale_name,
    }),
    helper.display({
      id: "link",
      header: "Vínculo",
      meta: { className: "whitespace-normal" },
      cell: (info) => linkCell(info.row.original),
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <ActionsMenu label={codeMenuLabel(productCodeOf(info.row.original))} entries={entriesFor(info.row.original)} />
      ),
    }),
  ]);

  const empty =
    others.length === 0 && filters.vinculado === "false" ? (
      <EmptyState
        icon={Link2}
        title="Nenhum código sem vínculo"
        description="Todos os produtos que a balança já enviou estão vinculados. Quando chegar um novo, ele aparece aqui."
        action={
          <Button type="button" variant="outline" onClick={() => setFilters({ vinculado: "todos" })}>
            Ver todos os códigos
          </Button>
        }
      />
    ) : others.length === 0 && filters.vinculado === "todos" ? (
      <EmptyState
        icon={Link2}
        title="Nenhum produto ainda"
        description="Os produtos aparecem aqui quando chega o primeiro ticket que os usa. Só a balança cria os códigos; aqui você vincula cada um a um produto do estoque."
      />
    ) : (
      <FilteredEmpty
        description="Nenhum código corresponde à busca ou aos filtros escolhidos. Confira o que você digitou ou limpe os filtros."
        onClear={clearFilters}
      />
    );

  return (
    <div className="flex flex-col">
      <PageHeader
        title="Produtos da balança"
        count={total === undefined ? undefined : codeCountText(total, filters.vinculado === "false")}
        description={PRODUCTS_DESCRIPTION}
      />
      <CodesNav />
      <FoundAnnouncement
        text={isFiltered && total !== undefined && !aliases.isFetching ? codesFoundText(total) : ""}
      />
      <div className="mb-4">
        <FilterBar<FilterValues>
          search={
            <SearchInput
              value={filters.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar produtos"
              placeholder="Buscar pelo nome ou código na balança"
            />
          }
          values={{ vinculado: filters.vinculado, balanca: filters.balanca, produto: filters.produto }}
          onChange={(next) =>
            setFilters({
              ...next,
              ...(next.produto &&
              next.produto !== filters.produto &&
              (next.vinculado === "false" || next.vinculado === "sem-estoque")
                ? { vinculado: "true" as const }
                : {}),
            })
          }
          renderFilters={(draft, change) => (
            <>
              <FilterField kind="select">
                <ProductLinkFilterSelect value={draft.vinculado} onChange={(vinculado) => change({ vinculado })} />
              </FilterField>
              {scales.show ? (
                <FilterField kind="select">
                  <ScaleFilter value={draft.balanca} options={scales.options} onChange={(balanca) => change({ balanca })} />
                </FilterField>
              ) : null}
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
          chips={phoneChips([
            {
              key: "vinculado",
              label: "Vínculo",
              value:
                filters.vinculado === "false"
                  ? null
                  : (PRODUCT_LINK_OPTIONS.find((option) => option.value === filters.vinculado)?.label ?? null),
              onRemove: () => setFilters({ vinculado: null }),
            },
            {
              key: "balanca",
              label: "Balança",
              value: scaleName,
              onRemove: () => setFilters({ balanca: null }),
            },
            { key: "produto", label: "Produto", value: linkedName, onRemove: () => setFilters({ produto: null }) },
          ])}
          filterCount={scales.show ? 3 : 2}
          sheetFrom={2}
          activeCount={activeKeys.filter((key) => key !== "busca").length}
          isFiltered={isFiltered}
          onClear={clearFilters}
        />
      </div>
      <DataTable<ProductAlias>
        caption="Códigos de produtos da balança"
        columns={columns}
        data={aliases.data?.data}
        total={total}
        getRowId={(alias) => alias.id}
        isPending={aliases.isPending}
        isFetching={aliases.isFetching}
        error={aliases.error}
        onRetry={() => void aliases.refetch()}
        empty={empty}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(alias) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-1 flex-col gap-1">
              <span className={alias.name === null ? "text-muted-foreground" : "font-medium"}>
                {alias.name ?? `Código ${alias.external_id}`}
              </span>
              <span className="text-sm text-muted-foreground">
                {[alias.name === null ? null : `código ${alias.external_id}`, alias.scale_name]
                  .filter(Boolean)
                  .join(" · ")}
              </span>
              {linkCell(alias, true)}
            </div>
            <ActionsMenu label={codeMenuLabel(productCodeOf(alias))} entries={entriesFor(alias)} />
          </div>
        )}
      />
      {action?.mode === "link" ? (
        <LinkAliasDialog
          code={action.code}
          open={open}
          onOpenChange={setOpen}
          onLinked={() => setLeftList(filters.vinculado === "false")}
          onCloseAutoFocus={(event) => {
            if (!leftList) return;
            event.preventDefault();
            focusPageHeading();
          }}
        />
      ) : null}
      {action?.mode === "mark" || action?.mode === "unmark" ? (
        <NoStockDialog
          code={action.code}
          mark={action.mode === "mark"}
          open={open}
          onOpenChange={setOpen}
          onDone={() => setLeftList(action.mode === "mark" ? filters.vinculado === "false" : filters.vinculado === "sem-estoque")}
          onCloseAutoFocus={(event) => {
            if (!leftList) return;
            event.preventDefault();
            focusPageHeading();
          }}
        />
      ) : null}
      {action?.mode === "unlink" ? (
        <UnlinkAliasDialog
          code={action.code}
          open={open}
          onOpenChange={setOpen}
          onUnlinked={() => setLeftList(true)}
          onCloseAutoFocus={(event) => {
            if (!leftList) return;
            event.preventDefault();
            focusPageHeading();
          }}
        />
      ) : null}
    </div>
  );
}

export function ProductAliasesPage() {
  const canRead = useCan("product_alias:read");
  return canRead ? <ProductsList /> : <ForbiddenState />;
}
