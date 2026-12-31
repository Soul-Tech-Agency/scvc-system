"use client";

import { CheckCircle2, CircleSlash, Hourglass, XCircle } from "lucide-react";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { DownloadButton } from "@/components/shared/download-button";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { HomologationBadge } from "@/components/shared/invoice-badges";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { formatCount, formatDateTime } from "@/lib/formatters";
import { usePaginationParams } from "@/lib/list-params";

import { downloadVoidingFile, useNumberVoidings, type NumberVoiding } from "../api/number-voidings";
import { voidingCountText } from "../lib/labels";
import { isForbidden } from "../lib/page-errors";
import { InvoicesNav } from "./fiscal-section-nav";
import { ListCount } from "./page-parts";
import { VOID_TEXTS, VoidNumbersDialog, rangeText, useCompanyHasCpf } from "./void-numbers-dialog";

export const VOIDINGS_TEXTS = {
  title: "Inutilizações",
  description: "Os números de nota que não foram usados e a empresa informou à SEFAZ.",
  caption: "Lista de inutilizações",
  emptyTitle: "Nenhuma inutilização ainda",
  emptyText: "Quando um número de nota ficar sem uso, inutilize-o aqui para a SEFAZ saber.",
} as const;

function VoidingBadge({ status }: { status: string }) {
  switch (status) {
    case "registered":
      return <StatusBadge variant="success" icon={CheckCircle2} label="Registrada" />;
    case "rejected":
      return <StatusBadge variant="destructive" icon={XCircle} label="Recusada pela SEFAZ" />;
    case "sending":
      return <StatusBadge variant="info" icon={Hourglass} label="Enviando à SEFAZ" />;
    default:
      return <span>{status}</span>;
  }
}

function Numbers({ voiding }: { voiding: NumberVoiding }) {
  return (
    <span className="flex flex-col items-start gap-1">
      <span className="font-medium tabular-nums">{rangeText(voiding.first_number, voiding.last_number)}</span>
      <span className="text-muted-foreground">{`Série ${voiding.series}`}</span>
      {voiding.environment === "homologation" ? <HomologationBadge /> : null}
    </span>
  );
}

function Answer({ voiding }: { voiding: NumberVoiding }) {
  return (
    <span className="flex flex-col items-start gap-1 wrap-anywhere">
      <VoidingBadge status={voiding.status} />
      {voiding.protocol ? <span className="tabular-nums">{`Protocolo ${voiding.protocol}`}</span> : null}
      {voiding.status === "sending" ? <span>{voiding.late ? VOID_TEXTS.late : VOID_TEXTS.gateway}</span> : null}
      {voiding.status === "rejected" ? <span>{`${voiding.code} · ${voiding.message}`}</span> : null}
    </span>
  );
}

function sentText({ sent_at, sent_by_name }: NumberVoiding): string {
  return `${formatDateTime(sent_at)}${sent_by_name ? ` por ${sent_by_name}` : ""}`;
}

function DownloadXml({ voiding }: { voiding: NumberVoiding }) {
  if (voiding.status !== "registered") return null;
  return (
    <DownloadButton fetchFile={() => downloadVoidingFile(voiding)}>
      <span aria-hidden="true">Baixar XML</span>
      <span className="sr-only">
        {`Baixar XML ${voiding.count === 1 ? "do número" : "dos números"} ${rangeText(voiding.first_number, voiding.last_number)}, série ${voiding.series}`}
      </span>
    </DownloadButton>
  );
}

const helper = createDataTableColumnHelper<NumberVoiding>();
const COLUMNS = helper.columns([
  helper.display({ id: "numbers", header: "Números", cell: (info) => <Numbers voiding={info.row.original} /> }),
  helper.display({
    id: "count",
    header: "Quantidade",
    meta: { align: "right" },
    cell: (info) => formatCount(info.row.original.count),
  }),
  helper.display({
    id: "situation",
    header: "Situação",
    meta: { className: "whitespace-normal" },
    cell: (info) => <Answer voiding={info.row.original} />,
  }),
  helper.display({
    id: "reason",
    header: "Motivo",
    meta: { className: "whitespace-normal wrap-anywhere" },
    cell: (info) => info.row.original.reason,
  }),
  helper.display({
    id: "sent",
    header: "Enviada",
    meta: { className: "whitespace-normal" },
    cell: (info) => sentText(info.row.original),
  }),
  helper.display({
    id: "actions",
    header: "Ações",
    meta: { align: "right", hiddenHeader: true },
    cell: (info) => <DownloadXml voiding={info.row.original} />,
  }),
]);

function NumberVoidingsList() {
  const canVoid = useCan("invoice:update");
  const hasCpf = useCompanyHasCpf();
  const pagination = usePaginationParams();
  const voidings = useNumberVoidings(pagination.apiParams);
  const [voiding, setVoiding] = useState(false);

  if (isForbidden(voidings.error)) return <ForbiddenState />;

  const total = voidings.data?.meta.total;
  const voidButton = canVoid && !hasCpf ? (
    <Button type="button" onClick={() => setVoiding(true)}>
      <CircleSlash aria-hidden="true" data-icon="inline-start" />
      {VOID_TEXTS.title}
    </Button>
  ) : null;

  return (
    <div className="flex flex-col">
      <PageHeader
        title={VOIDINGS_TEXTS.title}
        count={<ListCount text={total === undefined ? null : voidingCountText(total)} />}
        description={VOIDINGS_TEXTS.description}
        primaryAction={voidButton}
      />
      {canVoid && hasCpf ? <p className="max-w-prose pb-6">{VOID_TEXTS.needsCnpj}</p> : null}
      <InvoicesNav />
      <DataTable<NumberVoiding>
        caption={VOIDINGS_TEXTS.caption}
        columns={COLUMNS}
        data={voidings.data?.data}
        total={total}
        getRowId={(row) => row.id}
        isPending={voidings.isPending}
        isFetching={voidings.isFetching}
        error={voidings.error}
        onRetry={() => void voidings.refetch()}
        empty={
          <EmptyState
            icon={CircleSlash}
            title={VOIDINGS_TEXTS.emptyTitle}
            description={hasCpf ? null : VOIDINGS_TEXTS.emptyText}
          />
        }
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(row) => (
          <div className="flex flex-col items-start gap-2 text-sm">
            <Numbers voiding={row} />
            <Answer voiding={row} />
            <span className="wrap-anywhere">{row.reason}</span>
            <span className="text-muted-foreground">{sentText(row)}</span>
            <DownloadXml voiding={row} />
          </div>
        )}
      />
      <VoidNumbersDialog open={voiding} onOpenChange={setVoiding} />
    </div>
  );
}

export function NumberVoidingsPage() {
  const canRead = useCan("invoice:read");
  return canRead ? <NumberVoidingsList /> : <ForbiddenState />;
}
