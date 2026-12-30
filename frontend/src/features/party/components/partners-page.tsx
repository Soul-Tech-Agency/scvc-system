"use client";

import { CircleCheck, Handshake, MoreHorizontal, Plus, SearchX } from "lucide-react";
import Link from "next/link";
import { parseAsStringLiteral } from "nuqs";
import { useId, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { CLEAR_FILTERS_LABEL, FilterBar, useFilterOnPaper } from "@/components/shared/filter-bar";
import { FilterField } from "@/components/shared/filter-field";
import { FilterSelect } from "@/components/shared/filter-select";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Document, Phone } from "@/components/shared/formatted-values";
import { PageHeader } from "@/components/shared/page-header";
import { SearchInput } from "@/components/shared/search-input";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Switch } from "@/components/ui/switch";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { useActiveCompany, useCan } from "@/lib/account/active-company-context";
import { isApiError } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { searchParser, useListFilters, usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { SHAREHOLDER_ACCOUNT_READ } from "@/lib/permissions";
import { SHAREHOLDER_LIST_PATH, SHAREHOLDER_LIST_TITLE } from "@/lib/records/shareholders";
import {
  PARTNER_TYPES,
  PARTNER_TYPE_LABELS,
  type Partner,
  type PartnerListParams,
} from "@/lib/records/partners";

import { usePartners, useRemovePartner } from "../api/partners";
import { IncompleteBadge } from "./partner-incomplete";
import {
  INCOMPLETE_FILTER_VALUE,
  NEW_PARTNER_PATH,
  PARTNER_INCOMPLETE_TEXTS,
  partnerCountText,
  partnerPath,
  partnerPaymentAccountsPath,
  partnerWithholdingsPath,
  partnersFoundText,
} from "./partner-labels";
import { PARTNER_PAGE_LABELS } from "./partner-section-nav";

export const PARTNERS_TITLE = "Parceiros";

const partnerFilters = {
  busca: searchParser,
  tipo: parseAsStringLiteral(PARTNER_TYPES),
  incompletos: parseAsStringLiteral([INCOMPLETE_FILTER_VALUE] as const),
};

const TYPE_OPTIONS = PARTNER_TYPES.map((type) => ({
  value: type,
  label: PARTNER_TYPE_LABELS[type],
}));

const NAME_LINK =
  "rounded-sm font-medium underline decoration-muted-foreground underline-offset-4 hover:decoration-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none";

function PartnerPhone({ partner, className }: { partner: Partner; className?: string }) {
  const others = partner.phones.length - 1;
  return (
    <span className="flex flex-wrap items-center gap-1.5">
      <Phone value={partner.phone} emptyText="Sem telefone" className={className} />
      {others > 0 ? (
        <Badge variant="outline">
          <span aria-hidden="true">{`+${others}`}</span>
          <span className="sr-only">{`e mais ${others === 1 ? "1 telefone" : `${others} telefones`}`}</span>
        </Badge>
      ) : null}
    </span>
  );
}

function PartnerName({ partner }: { partner: Partner }) {
  return (
    <span className="flex flex-wrap items-center gap-x-2 gap-y-1">
      <Link href={partnerPath(partner.id)} className={NAME_LINK}>
        {partner.name}
      </Link>
      {partner.incomplete ? <IncompleteBadge /> : null}
    </span>
  );
}

function IncompleteOnlySwitch({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
}) {
  const id = useId();
  useFilterOnPaper(PARTNER_INCOMPLETE_TEXTS.onlyIncomplete, checked ? "" : null);
  return (
    <div className="flex min-h-11 items-center gap-2 md:min-h-10">
      <Switch id={id} checked={checked} onCheckedChange={onChange} />
      <Label htmlFor={id} className="font-normal">
        {PARTNER_INCOMPLETE_TEXTS.onlyIncomplete}
      </Label>
    </div>
  );
}

function PartnerTypes({ partner }: { partner: Partner }) {
  return (
    <span className="flex flex-wrap gap-1">
      {partner.types.map((type) => (
        <Badge key={type} variant="outline">
          {PARTNER_TYPE_LABELS[type]}
        </Badge>
      ))}
    </span>
  );
}

function PartnerActions({
  partner,
  canUpdate,
  canDelete,
  onRemove,
}: {
  partner: Partner;
  canUpdate: boolean;
  canDelete: boolean;
  onRemove: (partner: Partner) => void;
}) {
  const canReadAccounts = useCan("partner_payment_account:read");
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const canReadWithholdings = useCan("withholding_tax:read") && isGrainMerchant;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={`Ações de ${partner.name}`}
          className="max-md:size-11"
        >
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto">
        <DropdownMenuItem asChild className="max-md:min-h-11">
          <Link href={partnerPath(partner.id)}>{canUpdate ? "Editar" : "Ver"}</Link>
        </DropdownMenuItem>
        {canReadAccounts ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={partnerPaymentAccountsPath(partner.id)}>
              {PARTNER_PAGE_LABELS.paymentAccounts}
            </Link>
          </DropdownMenuItem>
        ) : null}
        {canReadWithholdings ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={partnerWithholdingsPath(partner.id)}>
              {PARTNER_PAGE_LABELS.withholdings}
            </Link>
          </DropdownMenuItem>
        ) : null}
        {canDelete ? (
          <>
            <DropdownMenuSeparator />
            <DropdownMenuItem
              variant="destructive"
              className="max-md:min-h-11"
              onSelect={() => onRemove(partner)}
            >
              Remover
            </DropdownMenuItem>
          </>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

function PartnersList() {
  const canReadPositions = useCan(SHAREHOLDER_ACCOUNT_READ);
  const isGrainMerchant = useActiveCompany()?.company.kind === "grain_merchant";
  const canCreate = useCan("partner:create");
  const canUpdate = useCan("partner:update");
  const canDelete = useCan("partner:delete");
  const pagination = usePaginationParams();
  const { filters, setFilters, clearFilters, isFiltered, activeKeys } =
    useListFilters(partnerFilters);
  const params: PartnerListParams = {
    ...pagination.apiParams,
    ...(filters.busca ? { search: filters.busca } : {}),
    ...(filters.tipo ? { type: filters.tipo } : {}),
    ...(filters.incompletos ? { incomplete: true } : {}),
  };
  const partners = usePartners(params);
  const remove = useRemovePartner();
  const [target, setTarget] = useState<Partner | null>(null);
  const [removing, setRemoving] = useState(false);
  const [removed, setRemoved] = useState(false);

  if (isApiError(partners.error) && partners.error.status === 403) {
    return <ForbiddenState />;
  }

  const rows = partners.data?.data;
  const total = partners.data?.meta.total;

  const askRemoval = (partner: Partner) => {
    setTarget(partner);
    setRemoved(false);
    setRemoving(true);
  };

  const helper = createDataTableColumnHelper<Partner>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal" },
      cell: (info) => <PartnerName partner={info.row.original} />,
    }),
    helper.display({
      id: "document",
      header: "Documento",
      cell: (info) => (
        <Document value={info.row.original.document} emptyText={PARTNER_INCOMPLETE_TEXTS.noDocumentHidden} />
      ),
    }),
    helper.display({
      id: "phone",
      header: "Telefone",
      cell: (info) => <PartnerPhone partner={info.row.original} />,
    }),
    helper.display({
      id: "types",
      header: "Tipos",
      meta: { className: "whitespace-normal" },
      cell: (info) => <PartnerTypes partner={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => (
        <PartnerActions
          partner={info.row.original}
          canUpdate={canUpdate}
          canDelete={canDelete}
          onRemove={askRemoval}
        />
      ),
    }),
  ]);

  const newPartner = (label: string) => (
    <Button asChild>
      <Link href={NEW_PARTNER_PATH}>
        <Plus aria-hidden="true" data-icon="inline-start" />
        {label}
      </Link>
    </Button>
  );

  const onlyIncomplete = filters.incompletos !== null && !filters.busca && !filters.tipo;

  const empty = onlyIncomplete ? (
    <EmptyState
      icon={CircleCheck}
      title={PARTNER_INCOMPLETE_TEXTS.emptyTitle}
      description={PARTNER_INCOMPLETE_TEXTS.emptyText}
      action={
        <Button type="button" variant="outline" onClick={clearFilters}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  ) : isFiltered ? (
    <EmptyState
      icon={SearchX}
      title="Nada encontrado"
      description="Nenhum parceiro corresponde à busca ou ao tipo escolhido. Confira o que você digitou ou limpe os filtros."
      action={
        <Button type="button" variant="outline" onClick={clearFilters}>
          {CLEAR_FILTERS_LABEL}
        </Button>
      }
    />
  ) : (
    <EmptyState
      icon={Handshake}
      title="Nenhum parceiro cadastrado"
      description="Cadastre quem negocia com a companhia: clientes, produtores, transportadoras e motoristas."
      action={canCreate ? newPartner("Cadastrar parceiro") : undefined}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={PARTNERS_TITLE}
        count={total === undefined ? undefined : partnerCountText(total)}
        description={filters.incompletos ? PARTNER_INCOMPLETE_TEXTS.onlyIncompleteHelper : undefined}
        primaryAction={canCreate ? newPartner("Novo parceiro") : undefined}
        links={canReadPositions && isGrainMerchant ? [{ label: SHAREHOLDER_LIST_TITLE, href: SHAREHOLDER_LIST_PATH }] : []}
      />
      <p aria-live="polite" className="sr-only">
        {isFiltered && total !== undefined && !partners.isFetching ? partnersFoundText(total) : ""}
      </p>
      <div className="mb-4">
        <FilterBar
          search={
            <SearchInput
              value={filters.busca}
              onSearch={(busca) => setFilters({ busca: busca || null })}
              label="Buscar parceiros"
              placeholder="Buscar por nome, documento ou telefone"
            />
          }
          values={{ tipo: filters.tipo, incompletos: filters.incompletos }}
          onChange={(next) => setFilters({ tipo: next.tipo, incompletos: next.incompletos })}
          renderFilters={(values, change) => (
            <>
              <FilterField kind="select">
                <FilterSelect
                  label="Tipo"
                  value={values.tipo}
                  onChange={(value) =>
                    change({ tipo: TYPE_OPTIONS.find((option) => option.value === value)?.value ?? null })
                  }
                  options={TYPE_OPTIONS}
                  allOptionLabel="Todos os tipos"
                />
              </FilterField>
              <FilterField kind="switch">
                <IncompleteOnlySwitch
                  checked={values.incompletos !== null}
                  onChange={(on) => change({ incompletos: on ? INCOMPLETE_FILTER_VALUE : null })}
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
      <DataTable<Partner>
        caption="Lista de parceiros"
        columns={columns}
        data={rows}
        total={total}
        getRowId={(partner) => partner.id}
        isPending={partners.isPending}
        isFetching={partners.isFetching}
        error={partners.error}
        onRetry={() => void partners.refetch()}
        empty={empty}
        mobileRow={(partner) => (
          <div className="flex items-start justify-between gap-3">
            <div className="flex min-w-0 flex-col gap-1">
              <PartnerName partner={partner} />
              {partner.document ? (
                <Document value={partner.document} className="text-sm text-muted-foreground" />
              ) : null}
              {partner.phone ? <PartnerPhone partner={partner} className="text-sm text-muted-foreground" /> : null}
              <PartnerTypes partner={partner} />
            </div>
            <PartnerActions
              partner={partner}
              canUpdate={canUpdate}
              canDelete={canDelete}
              onRemove={askRemoval}
            />
          </div>
        )}
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
      />
      <ConfirmDialog
        open={removing}
        onOpenChange={setRemoving}
        title={`Remover o parceiro ${target?.name ?? ""}?`}
        description="Ele sai da lista de parceiros. Esta ação não pode ser desfeita."
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        onCloseAutoFocus={(event) => {
          if (!removed) return;
          event.preventDefault();
          focusPageHeading();
        }}
        onConfirm={async () => {
          if (!target) return;
          await remove.mutateAsync(target.id);
          setRemoved(true);
          notify.success("Parceiro removido.");
        }}
      />
    </div>
  );
}

export function PartnersPage() {
  const canRead = useCan("partner:read");
  if (!canRead) return <ForbiddenState />;
  return <PartnersList />;
}
