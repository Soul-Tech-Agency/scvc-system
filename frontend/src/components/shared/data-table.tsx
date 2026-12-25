"use client";

import {
  createColumnHelper,
  functionalUpdate,
  rowPaginationFeature,
  tableFeatures,
  useTable,
  type ColumnDefTemplate,
  type ColumnHelper,
  type PaginationState,
  type RowData,
  type Updater,
} from "@tanstack/react-table";
import { useEffect, type ReactNode } from "react";

import { DataTablePagination } from "@/components/shared/data-table-pagination";
import { ErrorAlert } from "@/components/shared/error-state";
import { LoadingState } from "@/components/shared/loading-state";
import {
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { errorMessage } from "@/lib/api/api-error";
import { PAGE_SIZES } from "@/lib/list-params";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

export type DataTableColumnMeta = {
  align?: "left" | "right";
  hiddenHeader?: boolean;
  className?: string;
};

export const dataTableFeatures = tableFeatures({
  rowPaginationFeature,
  columnMeta: {} as DataTableColumnMeta,
});

export type DataTableFeatures = typeof dataTableFeatures;

export type DataTableColumns<TData extends RowData> = ReturnType<
  ColumnHelper<DataTableFeatures, TData>["columns"]
>;

export function createDataTableColumnHelper<TData extends RowData>() {
  return createColumnHelper<DataTableFeatures, TData>();
}

export type DataTablePaginationState = {
  page: number;
  perPage: number;
  onPageChange: (page: number) => void;
  onPerPageChange: (perPage: number) => void;
  pageSizes?: readonly number[];
};

export type DataTableProps<TData extends RowData> = {
  caption: string;
  columns: DataTableColumns<TData>;
  data: readonly TData[] | undefined;
  total?: number;
  getRowId: (row: TData) => string;
  isPending: boolean;
  isFetching?: boolean;
  error?: unknown;
  onRetry?: () => void;
  empty: ReactNode;
  mobileRow?: (row: TData) => ReactNode;
  pagination?: DataTablePaginationState;
};

const NO_ROWS: never[] = [];
const DESKTOP_QUERY = "(min-width: 768px)";

function renderTemplate<TProps extends object>(
  template: ColumnDefTemplate<TProps> | undefined,
  props: TProps,
): ReactNode {
  if (template === undefined) return null;
  return typeof template === "function" ? template(props) : template;
}

function alignClass(meta: DataTableColumnMeta | undefined): string | undefined {
  return meta?.align === "right" ? "text-right tabular-nums" : undefined;
}

export function DataTable<TData extends RowData>({
  caption,
  columns,
  data,
  total,
  getRowId,
  isPending,
  isFetching = false,
  error,
  onRetry,
  empty,
  mobileRow,
  pagination,
}: DataTableProps<TData>) {
  const isDesktop = useMediaQuery(DESKTOP_QUERY, true);
  const rows = data ?? NO_ROWS;
  const page = pagination?.page ?? 1;
  const perPage = pagination?.perPage ?? Math.max(rows.length, 1);
  const pageSizes = pagination?.pageSizes ?? PAGE_SIZES;
  const rowCount = total ?? rows.length;
  const current: PaginationState = { pageIndex: page - 1, pageSize: perPage };

  const changePagination = (updater: Updater<PaginationState>) => {
    if (!pagination) return;
    const next = functionalUpdate(updater, current);
    if (next.pageSize !== current.pageSize) {
      pagination.onPerPageChange(next.pageSize);
    } else if (next.pageIndex !== current.pageIndex) {
      pagination.onPageChange(next.pageIndex + 1);
    }
  };

  const pageCount = Math.max(1, Math.ceil(rowCount / perPage));
  const pastLastPage =
    pagination !== undefined && data !== undefined && rows.length === 0 && rowCount > 0 && page > pageCount;
  const goToPage = pagination?.onPageChange;

  useEffect(() => {
    if (pastLastPage && !isFetching && goToPage) goToPage(pageCount);
  }, [pastLastPage, isFetching, goToPage, pageCount]);

  const table = useTable({
    features: dataTableFeatures,
    columns,
    data: rows,
    getRowId: (row) => getRowId(row),
    manualPagination: true,
    rowCount,
    state: { pagination: current },
    onPaginationChange: changePagination,
  });

  if (isPending && !data) {
    return <LoadingState />;
  }

  if (error) {
    return (
      <ErrorAlert message={errorMessage(error)} onRetry={onRetry ?? (() => undefined)} />
    );
  }

  const tableRows = table.getRowModel().rows;
  const busy = isFetching || undefined;
  const showFooter =
    pagination !== undefined && (rowCount > Math.min(...pageSizes) || page > 1);
  const footer = showFooter ? (
    <DataTablePagination
      page={page}
      perPage={perPage}
      total={rowCount}
      pageSizes={pageSizes}
      onPageChange={(next) => table.setPageIndex(next - 1)}
      onPerPageChange={(size) => table.setPageSize(size)}
    />
  ) : null;

  if (pastLastPage) {
    return (
      <div className="flex flex-col gap-4">
        <LoadingState />
        {footer}
      </div>
    );
  }

  if (tableRows.length === 0) {
    return <div className="surface">{empty}</div>;
  }

  const scrolls = !isDesktop && !mobileRow;

  const body =
    !isDesktop && mobileRow ? (
      <ul
        aria-label={caption}
        aria-busy={busy}
        className={cn("@container/list flex flex-col gap-3", busy && "opacity-60")}
      >
        {tableRows.map((row) => (
          <li
            key={row.id}
            className="surface relative min-h-14 p-4 @max-[17rem]/list:[&_.justify-between]:flex-wrap @max-[17rem]/list:[&_.justify-between>*]:max-w-full @max-[17rem]/list:[&_.justify-between>*]:flex-wrap"
          >
            {mobileRow(row.original)}
          </li>
        ))}
      </ul>
    ) : (
      <div
        role={scrolls ? "region" : undefined}
        aria-label={scrolls ? caption : undefined}
        tabIndex={scrolls ? 0 : undefined}
        className={cn(
          "surface",
          scrolls &&
            "relative overflow-x-auto focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background focus-visible:outline-none [&_tr>:first-child]:sticky [&_tr>:first-child]:left-0 [&_tr>:first-child]:z-10 [&_td:first-child]:bg-card",
          busy && "opacity-60",
        )}
      >
        <table
          data-slot="table"
          aria-busy={busy}
          className="w-full caption-bottom text-sm"
        >
          <caption className="sr-only">{caption}</caption>
          <TableHeader className="[&_tr]:border-b-0 print:[&_tr]:border-b">
            {table.getHeaderGroups().map((group) => (
              <TableRow key={group.id} className="hover:bg-transparent">
                {group.headers.map((header) => {
                  const meta = header.column.columnDef.meta;
                  return (
                    <TableHead
                      key={header.id}
                      scope="col"
                      className={cn(
                        "bg-card px-3 text-muted-foreground first:rounded-tl-xl last:rounded-tr-xl shadow-[inset_0_-1px_0_var(--border)]",
                        !scrolls && "sticky top-14 z-10",
                        alignClass(meta),
                        meta?.className,
                      )}
                    >
                      {header.isPlaceholder ? null : meta?.hiddenHeader ? (
                        <span className="sr-only">
                          {renderTemplate(header.column.columnDef.header, header.getContext())}
                        </span>
                      ) : (
                        renderTemplate(header.column.columnDef.header, header.getContext())
                      )}
                    </TableHead>
                  );
                })}
              </TableRow>
            ))}
          </TableHeader>
          <TableBody>
            {tableRows.map((row) => (
              <TableRow
                key={row.id}
                className="h-10 hover:bg-accent last:hover:bg-transparent last:hover:*:bg-accent last:*:first:rounded-bl-xl last:*:last:rounded-br-xl"
              >
                {row.getAllCells().map((cell) => {
                  const meta = cell.column.columnDef.meta;
                  return (
                    <TableCell
                      key={cell.id}
                      className={cn("px-3 py-2", alignClass(meta), meta?.className)}
                    >
                      {renderTemplate(cell.column.columnDef.cell, cell.getContext())}
                    </TableCell>
                  );
                })}
              </TableRow>
            ))}
          </TableBody>
        </table>
      </div>
    );

  return (
    <div className="flex flex-col gap-4">
      {body}
      {footer}
    </div>
  );
}
