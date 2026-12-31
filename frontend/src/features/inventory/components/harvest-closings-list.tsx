"use client";

import { CheckCircle2, Sprout, TriangleAlert, Undo2 } from "lucide-react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { PageHeader } from "@/components/shared/page-header";
import { StatusBadge } from "@/components/shared/status-badge";
import { TextLink } from "@/components/shared/text-link";
import { formatDate } from "@/lib/formatters";
import { usePaginationParams } from "@/lib/list-params";
import { OUTDATED_CLOSING, harvestClosingPath, type HarvestClosing } from "@/lib/records/harvest-closings";

import { useHarvestClosingPage } from "../api/harvest-closings";
import { isForbidden } from "../lib/page-errors";
import { HARVEST_CLOSING_ENTRY_TEXTS } from "./harvest-closing-notice";

export const HARVEST_CLOSINGS_LIST_TEXTS = {
  caption: "Fechamentos de safra",
  empty: "Nenhuma safra fechada",
  emptyDescription: "Os fechamentos de safra da companhia aparecem aqui.",
  removedHarvest: "Safra removida",
  inForce: "Em vigor",
  reopened: "Reaberto",
};

function ClosingBadges({ closing }: { closing: HarvestClosing }) {
  return (
    <span className="flex flex-wrap items-center gap-2">
      {closing.status === "reopened" ? (
        <StatusBadge variant="secondary" icon={Undo2} label={HARVEST_CLOSINGS_LIST_TEXTS.reopened} />
      ) : (
        <StatusBadge variant="success" icon={CheckCircle2} label={HARVEST_CLOSINGS_LIST_TEXTS.inForce} />
      )}
      {closing.partial ? (
        <StatusBadge
          variant="warning"
          icon={TriangleAlert}
          label={HARVEST_CLOSING_ENTRY_TEXTS.partial}
          title={HARVEST_CLOSING_ENTRY_TEXTS.partialTitle}
        />
      ) : null}
      {closing.outdated ? (
        <StatusBadge
          variant="warning"
          icon={TriangleAlert}
          label={OUTDATED_CLOSING.label}
          title={OUTDATED_CLOSING.title}
        />
      ) : null}
    </span>
  );
}

function ClosingLink({ closing }: { closing: HarvestClosing }) {
  return (
    <TextLink href={harvestClosingPath(closing.id)}>
      {closing.harvest_name ?? HARVEST_CLOSINGS_LIST_TEXTS.removedHarvest}
    </TextLink>
  );
}

const helper = createDataTableColumnHelper<HarvestClosing>();
const columns = helper.columns([
  helper.display({
    id: "harvest",
    header: "Safra",
    meta: { className: "whitespace-normal" },
    cell: (info) => <ClosingLink closing={info.row.original} />,
  }),
  helper.display({
    id: "closed_at",
    header: "Fechada em",
    cell: (info) => formatDate(info.row.original.closed_at),
  }),
  helper.display({
    id: "status",
    header: "Situação",
    cell: (info) => <ClosingBadges closing={info.row.original} />,
  }),
]);

export function HarvestClosingsList() {
  const pagination = usePaginationParams();
  const closings = useHarvestClosingPage(pagination.page, pagination.perPage);

  if (isForbidden(closings.error)) return <ForbiddenState />;

  return (
    <div className="flex flex-col">
      <PageHeader title="Safras" />
      <DataTable<HarvestClosing>
        caption={HARVEST_CLOSINGS_LIST_TEXTS.caption}
        columns={columns}
        data={closings.data?.data}
        total={closings.data?.meta.total}
        getRowId={(closing) => closing.id}
        isPending={closings.isPending}
        isFetching={closings.isFetching}
        error={closings.error}
        onRetry={() => void closings.refetch()}
        empty={
          <EmptyState
            icon={Sprout}
            title={HARVEST_CLOSINGS_LIST_TEXTS.empty}
            description={HARVEST_CLOSINGS_LIST_TEXTS.emptyDescription}
          />
        }
        pagination={{
          page: pagination.page,
          perPage: pagination.perPage,
          onPageChange: pagination.setPage,
          onPerPageChange: pagination.setPerPage,
        }}
        mobileRow={(closing) => (
          <div className="flex min-w-0 flex-col gap-1">
            <ClosingLink closing={closing} />
            <span className="text-sm text-muted-foreground">{`Fechada em ${formatDate(closing.closed_at)}`}</span>
            <ClosingBadges closing={closing} />
          </div>
        )}
      />
    </div>
  );
}
