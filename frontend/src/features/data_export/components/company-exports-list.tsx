"use client";

import { Archive } from "lucide-react";
import Link from "next/link";
import { useQueryState } from "nuqs";
import { useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { DateTime, FileSize } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { REFRESH_LABEL } from "@/components/shared/still-waiting-notice";
import { Button } from "@/components/ui/button";
import { errorMessage } from "@/lib/api/api-error";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { paginationParsers } from "@/lib/list-params";
import { PICKER_PATH } from "@/lib/routes";
import { useNow } from "@/lib/use-now";

import {
  COMPANY_EXPORTS_PAGE_SIZE,
  canDownload,
  isBuilding,
  useCompanyExports,
  type CompanyExport,
} from "../api/company-exports";
import {
  CompanyExportBadge,
  CompanyExportDownloadLink,
  statusLine,
} from "./company-export-parts";
import { COMPANY_EXPORTS_TEXTS, readyText } from "./company-export-texts";

const PAGE_SIZES = [COMPANY_EXPORTS_PAGE_SIZE] as const;

function becameReady(
  before: readonly CompanyExport[] | undefined,
  after: readonly CompanyExport[] | undefined,
): string {
  if (!before || !after) return "";
  const previous = new Map(before.map((item) => [item.id, item.status]));
  return after
    .filter((item) => item.status === "ready" && previous.get(item.id) === "building")
    .map((item) => readyText(item.company_name))
    .join(" ");
}

function CompanyCell({ item }: { item: CompanyExport }) {
  const line = statusLine(item);
  return (
    <span className="flex flex-col gap-0.5">
      <span className="font-medium wrap-anywhere">{item.company_name}</span>
      {line ? <span className="text-sm text-muted-foreground">{line}</span> : null}
    </span>
  );
}

function MobileRow({ item, now }: { item: CompanyExport; now: number }) {
  const line = statusLine(item);
  return (
    <div className="flex flex-col gap-1.5">
      <span className="font-medium wrap-anywhere">{item.company_name}</span>
      {line ? <span className="text-sm text-muted-foreground">{line}</span> : null}
      <span className="flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
        <CompanyExportBadge status={item.status} />
        {item.size_bytes == null ? null : (
          <>
            <span aria-hidden="true">·</span>
            <FileSize bytes={item.size_bytes} />
          </>
        )}
      </span>
      {item.ready_at ? (
        <span className="text-sm text-muted-foreground tabular-nums">
          {COMPANY_EXPORTS_TEXTS.readyAt} <DateTime value={item.ready_at} />
        </span>
      ) : null}
      {item.expires_at ? (
        <span className="text-sm text-muted-foreground tabular-nums">
          {COMPANY_EXPORTS_TEXTS.expiresAt} <DateTime value={item.expires_at} format="date" />
        </span>
      ) : null}
      {canDownload(item, now) ? (
        <CompanyExportDownloadLink item={item} className="mt-1 h-11 w-full" />
      ) : null}
    </div>
  );
}

export function CompanyExportsList() {
  const [pagina, setPagina] = useQueryState("pagina", paginationParsers.pagina);
  const page = Math.max(1, pagina);
  const { query, timedOut } = useCompanyExports(page);
  const now = useNow();
  const rows = query.data?.data;
  const [watched, setWatched] = useState(rows);
  const [announcement, setAnnouncement] = useState("");

  if (rows !== watched) {
    setWatched(rows);
    const ready = becameReady(watched, rows);
    if (ready) setAnnouncement(ready);
  }

  const refresh = () => {
    void query.refetch().then((result) => {
      if (result.data && !isBuilding(result.data)) focusPageHeading();
    });
  };

  const helper = createDataTableColumnHelper<CompanyExport>();
  const columns = helper.columns([
    helper.display({
      id: "company",
      header: COMPANY_EXPORTS_TEXTS.company,
      meta: { className: "whitespace-normal" },
      cell: (info) => <CompanyCell item={info.row.original} />,
    }),
    helper.display({
      id: "situation",
      header: COMPANY_EXPORTS_TEXTS.situation,
      cell: (info) => <CompanyExportBadge status={info.row.original.status} />,
    }),
    helper.display({
      id: "size",
      header: COMPANY_EXPORTS_TEXTS.size,
      meta: { align: "right" },
      cell: (info) => <FileSize bytes={info.row.original.size_bytes} />,
    }),
    helper.display({
      id: "ready_at",
      header: COMPANY_EXPORTS_TEXTS.readyAt,
      meta: { align: "right", className: "whitespace-normal lg:whitespace-nowrap" },
      cell: (info) => <DateTime value={info.row.original.ready_at} />,
    }),
    helper.display({
      id: "expires_at",
      header: COMPANY_EXPORTS_TEXTS.expiresAt,
      meta: { align: "right" },
      cell: (info) => <DateTime value={info.row.original.expires_at} format="date" />,
    }),
    helper.display({
      id: "download",
      header: COMPANY_EXPORTS_TEXTS.actions,
      meta: { align: "right", hiddenHeader: true },
      cell: (info) =>
        canDownload(info.row.original, now) ? (
          <CompanyExportDownloadLink item={info.row.original} />
        ) : null,
    }),
  ]);

  const stillBuilding = timedOut && query.data !== undefined && isBuilding(query.data);

  return (
    <div className="flex flex-col gap-4">
      {stillBuilding ? (
        <div className="flex flex-wrap items-center gap-x-3 gap-y-2 text-sm">
          <p role="status" className="text-muted-foreground">
            {COMPANY_EXPORTS_TEXTS.stillBuilding}
          </p>
          <Button
            type="button"
            variant="outline"
            size="sm"
            onClick={refresh}
            className="max-md:h-11"
          >
            {REFRESH_LABEL}
          </Button>
        </div>
      ) : null}
      {query.error ? (
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      ) : null}
      {query.isPending ? (
        <LoadingState rows={3} mobileRows={3} />
      ) : rows ? (
        <DataTable<CompanyExport>
          caption={COMPANY_EXPORTS_TEXTS.caption}
          columns={columns}
          data={rows}
          total={query.data?.meta.total}
          getRowId={(item) => item.id}
          isPending={false}
          isFetching={query.isPlaceholderData}
          empty={
            <EmptyState
              icon={Archive}
              title={COMPANY_EXPORTS_TEXTS.emptyTitle}
              description={COMPANY_EXPORTS_TEXTS.emptyText}
              action={
                <Button asChild>
                  <Link href={PICKER_PATH}>{COMPANY_EXPORTS_TEXTS.emptyAction}</Link>
                </Button>
              }
            />
          }
          mobileRow={(item) => <MobileRow item={item} now={now} />}
          pagination={{
            page,
            perPage: COMPANY_EXPORTS_PAGE_SIZE,
            pageSizes: PAGE_SIZES,
            onPageChange: (next) => void setPagina(next > 1 ? next : null),
            onPerPageChange: () => undefined,
          }}
        />
      ) : null}
      <p role="status" className="sr-only">
        {announcement}
      </p>
    </div>
  );
}
