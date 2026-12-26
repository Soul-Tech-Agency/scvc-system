import "./process-shim";

import { QueryClient, QueryClientProvider, keepPreviousData, useQuery } from "@tanstack/react-query";
import { MoreHorizontal, Users } from "lucide-react";
import { parseAsStringLiteral } from "nuqs";
import { DropdownMenu } from "radix-ui";
import { useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { FilterBar } from "@/components/shared/filter-bar";
import { FilterSelect } from "@/components/shared/filter-select";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { SearchInput } from "@/components/shared/search-input";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { ApiError } from "@/lib/api/api-error";
import { formatDate } from "@/lib/formatters";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { todayInBrasilia, usePeriodParams } from "@/lib/period";
import { CircleCheck } from "lucide-react";

import { mount } from "./mount";

type Partner = {
  id: string;
  name: string;
  type: "customer" | "producer";
  owner: "company" | "third";
  createdOn: string;
  balance: number;
};

const ALL: Partner[] = Array.from({ length: 134 }, (_, index) => ({
  id: String(index + 1),
  name: `Parceiro ${index + 1}`,
  type: index % 2 === 0 ? "customer" : "producer",
  owner: index % 3 === 0 ? "company" : "third",
  createdOn: `2026-10-${String((index % 28) + 1).padStart(2, "0")}`,
  balance: (index + 1) * 12_345,
}));

const params = new URLSearchParams(window.location.search);
const SCENARIO = params.get("cenario");

declare global {
  interface Window {
    requests?: string[];
    failuresLeft?: number;
    releaseRequests?: () => number;
  }
}

window.failuresLeft = SCENARIO === "falha" ? 1 : 0;

let held: (() => void)[] = [];
window.releaseRequests = () => {
  const count = held.length;
  for (const resolve of held) resolve();
  held = [];
  return count;
};

function wait(): Promise<void> {
  if (SCENARIO === "lento") return new Promise((resolve) => held.push(resolve));
  return new Promise((resolve) => setTimeout(resolve, 150));
}

type Query = {
  page: number;
  perPage: number;
  search: string;
  type: string | null;
  owner: string | null;
  from?: string;
  to?: string;
};

async function fetchPartners(query: Query): Promise<{ data: Partner[]; total: number }> {
  window.requests = [...(window.requests ?? []), JSON.stringify(query)];
  await wait();
  if ((window.failuresLeft ?? 0) > 0) {
    window.failuresLeft = (window.failuresLeft ?? 1) - 1;
    throw new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." });
  }
  const needle = query.search.trim().toLowerCase();
  const rows = SCENARIO === "vazio"
    ? []
    : ALL.filter(
        (row) =>
          (needle === "" || row.name.toLowerCase().includes(needle)) &&
          (query.type === null || row.type === query.type) &&
          (query.owner === null || row.owner === query.owner),
      );
  const start = (query.page - 1) * query.perPage;
  return { data: rows.slice(start, start + query.perPage), total: rows.length };
}

const helper = createDataTableColumnHelper<Partner>();

function RowMenu({ partner, onRemove }: { partner: Partner; onRemove: (partner: Partner) => void }) {
  return (
    <DropdownMenu.Root>
      <DropdownMenu.Trigger asChild>
        <Button variant="ghost" size="icon" aria-label={`Ações de ${partner.name}`}>
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content
          align="end"
          style={{ background: "var(--popover)", padding: 4, border: "1px solid var(--border)" }}
        >
          <DropdownMenu.Item style={{ padding: 8 }}>Editar</DropdownMenu.Item>
          <DropdownMenu.Item
            style={{ padding: 8, color: "var(--destructive)" }}
            onSelect={() => onRemove(partner)}
          >
            Remover
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>
  );
}

const TYPE_OPTIONS = [
  { value: "customer", label: "Cliente" },
  { value: "producer", label: "Produtor" },
];
const OWNER_OPTIONS = [
  { value: "company", label: "Estoque da companhia" },
  { value: "third", label: "De terceiros" },
];

const filterParsers = {
  busca: searchParser,
  tipo: parseAsStringLiteral(["customer", "producer"] as const),
  dono: parseAsStringLiteral(["company", "third"] as const),
};

function List() {
  const pagination = usePaginationParams();
  const period = usePeriodParams({ defaultPreset: "30d" });
  const { filters, setFilters, clearFilters } = useListFilters(filterParsers);
  const [removing, setRemoving] = useState<Partner | null>(null);
  const [removed, setRemoved] = useState<string[]>([]);
  const wide = SCENARIO === "larga";
  const filterCount = SCENARIO === "tres-filtros" ? 3 : 2;

  const today = todayInBrasilia();
  const query: Query = {
    page: pagination.page,
    perPage: pagination.perPage,
    search: filters.busca,
    type: filters.tipo,
    owner: filters.dono,
    ...period.apiParams(today),
  };
  const result = useQuery({
    queryKey: ["partners", query],
    queryFn: () => fetchPartners(query),
    placeholderData: keepPreviousData,
  });

  const active =
    (filters.busca ? 1 : 0) +
    (filters.tipo ? 1 : 0) +
    (filters.dono ? 1 : 0) +
    (period.value.preset === "30d" ? 0 : 1);
  const isFiltered = active > 0;

  const columns = helper.columns([
    helper.accessor("name", {
      header: "Nome",
      cell: (info) => <a href={`#parceiro-${info.row.original.id}`}>{info.getValue()}</a>,
    }),
    helper.accessor("type", {
      header: "Tipo",
      cell: (info) => (
        <StatusBadge
          variant="outline"
          icon={Users}
          label={info.getValue() === "customer" ? "Cliente" : "Produtor"}
        />
      ),
    }),
    helper.accessor("createdOn", { header: "Cadastro", cell: (info) => formatDate(info.getValue()) }),
    helper.accessor("balance", {
      header: "Saldo",
      meta: { align: "right" },
      cell: (info) => `R$ ${(info.getValue() / 100).toFixed(2).replace(".", ",")}`,
    }),
    ...(wide
      ? [
          helper.accessor("owner", { header: "Estoque do parceiro na companhia inteira" }),
          helper.accessor("id", { header: "Identificador interno do cadastro do parceiro" }),
          helper.accessor("name", { id: "name2", header: "Nome completo para a emissão das notas" }),
          helper.accessor("createdOn", { id: "created2", header: "Data de cadastro em outro formato" }),
        ]
      : []),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { hiddenHeader: true },
      cell: (info) => <RowMenu partner={info.row.original} onRemove={setRemoving} />,
    }),
  ]);

  const rows = (result.data?.data ?? []).filter((row) => !removed.includes(row.id));
  const total = result.data?.total ?? 0;

  return (
    <>
      <PageHeader
        title="Parceiros"
        count={result.data ? `${total} parceiros` : undefined}
        description="Quem compra, vende ou transporta para a companhia."
      />
      <div className="flex flex-col gap-4">
        <FilterBar
          search={
            <SearchInput
              value={filters.busca}
              label="Buscar parceiros"
              placeholder="Buscar por nome ou documento"
              onSearch={(busca) => setFilters({ busca: busca === "" ? null : busca })}
            />
          }
          values={{ tipo: filters.tipo, dono: filters.dono }}
          onChange={(next) => setFilters({ tipo: next.tipo, dono: next.dono })}
          filterCount={filterCount}
          activeCount={active}
          isFiltered={isFiltered}
          onClear={() => {
            clearFilters();
            period.setValue({ preset: "30d", from: null, to: null });
          }}
          renderFilters={(values, change) => (
            <>
              <FilterSelect
                label="Tipo"
                value={values.tipo}
                onChange={(tipo) => change({ tipo: tipo === "customer" || tipo === "producer" ? tipo : null })}
                options={TYPE_OPTIONS}
              />
              <FilterSelect
                label="Estoque"
                value={values.dono}
                onChange={(dono) => change({ dono: dono === "company" || dono === "third" ? dono : null })}
                options={OWNER_OPTIONS}
              />
              {filterCount === 3 ? (
                <PeriodFilter
                  value={period.value}
                  onChange={period.setValue}
                />
              ) : null}
            </>
          )}
        />
        {filterCount === 2 ? (
          <div>
            <PeriodFilter
              value={period.value}
              onChange={period.setValue}
            />
          </div>
        ) : null}
        <DataTable<Partner>
          caption="Lista de parceiros"
          columns={columns}
          data={result.data ? rows : undefined}
          total={total}
          getRowId={(row) => row.id}
          isPending={result.isPending}
          isFetching={result.isFetching}
          error={result.error}
          onRetry={() => void result.refetch()}
          empty={
            isFiltered ? (
              <EmptyState
                icon={Users}
                title="Nada encontrado"
                description="Nenhum parceiro com esta busca ou estes filtros."
                action={
                  <Button
                    type="button"
                    variant="outline"
                    onClick={() => {
                      clearFilters();
                      period.setValue({ preset: "30d", from: null, to: null });
                    }}
                  >
                    Limpar filtros
                  </Button>
                }
              />
            ) : (
              <EmptyState
                icon={CircleCheck}
                title="Nenhum parceiro cadastrado"
                description="Cadastre quem compra, vende ou transporta."
              />
            )
          }
          mobileRow={
            wide
              ? undefined
              : (row) => (
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex min-w-0 flex-col gap-1">
                      <a href={`#parceiro-${row.id}`} className="font-medium">
                        {row.name}
                      </a>
                      <span className="text-sm text-muted-foreground">
                        {formatDate(row.createdOn)}
                      </span>
                    </div>
                    <RowMenu partner={row} onRemove={setRemoving} />
                  </div>
                )
          }
          pagination={{
            page: pagination.page,
            perPage: pagination.perPage,
            onPageChange: pagination.setPage,
            onPerPageChange: pagination.setPerPage,
          }}
        />
      </div>
      <ConfirmDialog
        open={removing !== null}
        onOpenChange={(open) => {
          if (!open) setRemoving(null);
        }}
        title={`Remover o parceiro ${removing?.name ?? ""}?`}
        description="Ele sai da lista de parceiros. Esta ação não pode ser desfeita."
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        onConfirm={async () => {
          if (removing) setRemoved((current) => [...current, removing.id]);
        }}
      />
    </>
  );
}

const client = new QueryClient({
  defaultOptions: { queries: { retry: false, staleTime: 0 } },
});

mount(
  <QueryClientProvider client={client}>
    <List />
  </QueryClientProvider>,
  { maxWidth: 1100 },
);
