"use client";

import { Archive, CalendarClock, Hourglass, MoreHorizontal } from "lucide-react";
import Link from "next/link";
import { useQueryState } from "nuqs";
import { useState } from "react";

import { CancelPurgeDialog } from "@/components/shared/cancel-purge-dialog";
import { CompanyKindBadge } from "@/components/shared/company-badges";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import type { Company } from "@/lib/account/queries";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { documentTypeLabel, formatDate, formatDocument } from "@/lib/formatters";
import { paginationParsers } from "@/lib/list-params";
import {
  COMPANY_EXPORTS_PATH,
  PICKER_PATH,
  removedCompanyPurgePath,
} from "@/lib/routes";

import { REMOVED_COMPANIES_PAGE_SIZE, useRemovedCompanies } from "../api/company-purge";
import {
  CANCEL_REQUEST_LABEL,
  DELETE_DATA_LABEL,
  EXPORTING_LABEL,
  REMOVED_COMPANIES_TITLE,
  removedCountText,
  scheduledBadgeText,
} from "./company-purge-labels";

export const REMOVED_COMPANIES_TEXTS = {
  crumb: "Companhias",
  current: "Removidas",
  description:
    "Quando uma companhia é removida, ninguém mais a abre, mas os dados dela continuam guardados. Quem é dono pode pedir para apagá-los de vez: antes, os dados vão para um arquivo .zip que só você baixa.",
  caption: "Lista de companhias removidas",
  noRequest: "Sem pedido",
  viewRequest: "Ver o pedido",
  viewExports: "Ver dados exportados",
  emptyTitle: "Nenhuma companhia removida",
  emptyText:
    "As companhias que você remover aparecem aqui, caso você queira apagar os dados delas.",
  emptyAction: "Voltar às companhias",
} as const;

const PAGE_SIZES = [REMOVED_COMPANIES_PAGE_SIZE] as const;

function DocumentLine({ company }: { company: Company }) {
  return (
    <span className="tabular-nums">
      {documentTypeLabel(company.document)} {formatDocument(company.document)}
    </span>
  );
}

function DeleteDataButton({ company, className }: { company: Company; className?: string }) {
  return (
    <Button asChild variant="outline" size="sm" className={className}>
      <Link
        href={removedCompanyPurgePath(company.id)}
        aria-label={`${DELETE_DATA_LABEL} de ${company.name}`}
      >
        {DELETE_DATA_LABEL}
      </Link>
    </Button>
  );
}

function Situation({ company, phone = false }: { company: Company; phone?: boolean }) {
  const purge = company.purge;
  if (purge?.status === "scheduled") {
    return (
      <StatusBadge
        variant="warning"
        icon={CalendarClock}
        label={scheduledBadgeText(purge.purge_at)}
        className="whitespace-normal"
      />
    );
  }
  if (purge?.status === "exporting") {
    return <StatusBadge variant="info" icon={Hourglass} label={EXPORTING_LABEL} />;
  }
  if (phone) return <DeleteDataButton company={company} className="h-11 w-full" />;
  return (
    <span className="flex flex-wrap items-center gap-x-3 gap-y-2">
      <span>{REMOVED_COMPANIES_TEXTS.noRequest}</span>
      <DeleteDataButton company={company} />
    </span>
  );
}

function RowActions({
  company,
  onCancel,
}: {
  company: Company;
  onCancel: (company: Company) => void;
}) {
  const status = company.purge?.status ?? null;
  return (
    <DropdownMenu>
      <DropdownMenuTrigger asChild>
        <Button
          type="button"
          variant="ghost"
          size="icon"
          aria-label={`Ações de ${company.name}`}
          className="max-md:size-11"
        >
          <MoreHorizontal aria-hidden="true" />
        </Button>
      </DropdownMenuTrigger>
      <DropdownMenuContent align="end" className="w-auto">
        {status === null ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={removedCompanyPurgePath(company.id)}>{DELETE_DATA_LABEL}</Link>
          </DropdownMenuItem>
        ) : null}
        {status === "scheduled" ? (
          <>
            <DropdownMenuItem asChild className="max-md:min-h-11">
              <Link href={removedCompanyPurgePath(company.id)}>
                {REMOVED_COMPANIES_TEXTS.viewRequest}
              </Link>
            </DropdownMenuItem>
            <DropdownMenuItem className="max-md:min-h-11" onSelect={() => onCancel(company)}>
              {CANCEL_REQUEST_LABEL}
            </DropdownMenuItem>
          </>
        ) : null}
        {status === "exporting" ? (
          <DropdownMenuItem asChild className="max-md:min-h-11">
            <Link href={COMPANY_EXPORTS_PATH}>{REMOVED_COMPANIES_TEXTS.viewExports}</Link>
          </DropdownMenuItem>
        ) : null}
      </DropdownMenuContent>
    </DropdownMenu>
  );
}

export function RemovedCompaniesPage() {
  const [pagina, setPagina] = useQueryState("pagina", paginationParsers.pagina);
  const page = Math.max(1, pagina);
  const removed = useRemovedCompanies(page);
  const [target, setTarget] = useState<Company | null>(null);
  const [canceling, setCanceling] = useState(false);
  const [canceled, setCanceled] = useState(false);

  const rows = removed.data?.data;
  const total = removed.data?.meta.total;

  const askCancel = (company: Company) => {
    setTarget(company);
    setCanceled(false);
    setCanceling(true);
  };

  const helper = createDataTableColumnHelper<Company>();
  const columns = helper.columns([
    helper.display({
      id: "name",
      header: "Nome",
      meta: { className: "whitespace-normal" },
      cell: (info) => (
        <span className="flex flex-col gap-0.5">
          <span className="font-medium wrap-anywhere">{info.row.original.name}</span>
          <span className="text-sm text-muted-foreground">
            <DocumentLine company={info.row.original} />
          </span>
        </span>
      ),
    }),
    helper.display({
      id: "kind",
      header: "Tipo",
      cell: (info) => <CompanyKindBadge kind={info.row.original.kind} />,
    }),
    helper.display({
      id: "removed_at",
      header: "Removida em",
      meta: { align: "right" },
      cell: (info) => formatDate(info.row.original.deleted_at),
    }),
    helper.display({
      id: "situation",
      header: "Situação",
      meta: { className: "whitespace-normal" },
      cell: (info) => <Situation company={info.row.original} />,
    }),
    helper.display({
      id: "actions",
      header: "Ações",
      meta: { align: "right", hiddenHeader: true },
      cell: (info) => <RowActions company={info.row.original} onCancel={askCancel} />,
    }),
  ]);

  return (
    <div className="mx-auto w-full max-w-4xl">
      <PageHeader
        title={REMOVED_COMPANIES_TITLE}
        count={total === undefined ? undefined : removedCountText(total)}
        description={REMOVED_COMPANIES_TEXTS.description}
        breadcrumb={
          <PageBreadcrumb
            trail={[{ label: REMOVED_COMPANIES_TEXTS.crumb, href: PICKER_PATH }]}
            current={REMOVED_COMPANIES_TEXTS.current}
          />
        }
      />
      {removed.isPending ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : (
        <DataTable<Company>
          caption={REMOVED_COMPANIES_TEXTS.caption}
          columns={columns}
          data={rows}
          total={total}
          getRowId={(company) => company.id}
          isPending={removed.isPending}
          isFetching={removed.isFetching}
          error={removed.error}
          onRetry={() => void removed.refetch()}
          empty={
            <EmptyState
              icon={Archive}
              title={REMOVED_COMPANIES_TEXTS.emptyTitle}
              description={REMOVED_COMPANIES_TEXTS.emptyText}
              action={
                <Button asChild>
                  <Link href={PICKER_PATH}>{REMOVED_COMPANIES_TEXTS.emptyAction}</Link>
                </Button>
              }
            />
          }
          mobileRow={(company) => (
            <div className="flex flex-col gap-2">
              <div className="flex items-start justify-between gap-3">
                <span className="font-medium wrap-anywhere">{company.name}</span>
                <RowActions company={company} onCancel={askCancel} />
              </div>
              <span className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
                <DocumentLine company={company} />
                <span aria-hidden="true">·</span>
                <CompanyKindBadge kind={company.kind} />
              </span>
              <span className="text-sm tabular-nums">
                Removida em {formatDate(company.deleted_at)}
              </span>
              <Situation company={company} phone />
            </div>
          )}
          pagination={{
            page,
            perPage: REMOVED_COMPANIES_PAGE_SIZE,
            pageSizes: PAGE_SIZES,
            onPageChange: (next) => void setPagina(next > 1 ? next : null),
            onPerPageChange: () => undefined,
          }}
        />
      )}
      <CancelPurgeDialog
        open={canceling}
        onOpenChange={setCanceling}
        target={{ kind: "removed", companyId: target?.id ?? "" }}
        companyName={target?.name ?? ""}
        onCanceled={() => setCanceled(true)}
        onCloseAutoFocus={(event) => {
          if (!canceled) return;
          event.preventDefault();
          focusPageHeading();
        }}
      />
    </div>
  );
}
