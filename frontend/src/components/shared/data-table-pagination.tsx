"use client";

import { ChevronLeft, ChevronRight } from "lucide-react";
import { useId } from "react";

import { Button } from "@/components/ui/button";
import {
  Pagination,
  PaginationContent,
  PaginationEllipsis,
  PaginationItem,
} from "@/components/ui/pagination";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@/components/ui/select";
import { formatCount } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";

export const PAGE_SIZE_LABEL = "Linhas por página";
export const PREVIOUS_LABEL = "Anterior";
export const NEXT_LABEL = "Próxima";
export const PREVIOUS_NAME = "Ir para a página anterior";
export const NEXT_NAME = "Ir para a próxima página";

const MAX_PAGE_NUMBERS = 5;

export type PageWindowItem = number | "ellipsis-start" | "ellipsis-end";

export function pageWindow(page: number, pageCount: number): PageWindowItem[] {
  if (pageCount <= MAX_PAGE_NUMBERS) {
    return Array.from({ length: pageCount }, (_, index) => index + 1);
  }
  const start = Math.min(Math.max(page - 1, 2), pageCount - 3);
  const end = start + 2;
  return [
    1,
    ...(start > 2 ? (["ellipsis-start"] as const) : []),
    start,
    start + 1,
    end,
    ...(end < pageCount - 1 ? (["ellipsis-end"] as const) : []),
    pageCount,
  ];
}

export function rangeText(page: number, perPage: number, total: number): string {
  const first = Math.min((page - 1) * perPage + 1, total);
  const last = Math.min(page * perPage, total);
  return `${formatCount(first)}–${formatCount(last)} de ${formatCount(total)}`;
}

export function pageOfText(page: number, pageCount: number): string {
  return `Página ${formatCount(page)} de ${formatCount(pageCount)}`;
}

export type DataTablePaginationProps = {
  page: number;
  perPage: number;
  total: number;
  pageSizes: readonly number[];
  onPageChange: (page: number) => void;
  onPerPageChange: (perPage: number) => void;
};

export function DataTablePagination({
  page,
  perPage,
  total,
  pageSizes,
  onPageChange,
  onPerPageChange,
}: DataTablePaginationProps) {
  const sizeId = useId();
  const isDesktop = useMediaQuery("(min-width: 768px)", true);
  const pageCount = Math.max(1, Math.ceil(total / perPage));
  const canPrevious = page > 1;
  const canNext = page < pageCount;

  const previous = (
    <Button
      type="button"
      variant="outline"
      aria-label={PREVIOUS_NAME}
      disabled={!canPrevious}
      onClick={() => onPageChange(Math.min(page - 1, pageCount))}
      className="max-md:flex-1"
    >
      <ChevronLeft aria-hidden="true" data-icon="inline-start" />
      {PREVIOUS_LABEL}
    </Button>
  );
  const next = (
    <Button
      type="button"
      variant="outline"
      aria-label={NEXT_NAME}
      disabled={!canNext}
      onClick={() => onPageChange(page + 1)}
      className="max-md:flex-1"
    >
      {NEXT_LABEL}
      <ChevronRight aria-hidden="true" data-icon="inline-end" />
    </Button>
  );

  if (!isDesktop) {
    return (
      <Pagination className="mx-0">
        <div className="flex w-full items-center gap-2">
          {previous}
          <p className="shrink-0 text-sm tabular-nums">
            {pageOfText(page, pageCount)}
          </p>
          {next}
        </div>
      </Pagination>
    );
  }

  return (
    <div className="flex flex-wrap items-center justify-between gap-4">
      <p className="text-sm text-muted-foreground tabular-nums">
        {page > pageCount ? pageOfText(page, pageCount) : rangeText(page, perPage, total)}
      </p>
      <div className="flex flex-wrap items-center gap-4 print:hidden">
        {pageSizes.length > 1 ? (
          <div className="flex items-center gap-2">
            <label htmlFor={sizeId} className="text-sm font-medium">
              {PAGE_SIZE_LABEL}
            </label>
            <Select
              value={String(perPage)}
              onValueChange={(value) => onPerPageChange(Number(value))}
            >
              <SelectTrigger id={sizeId} size="sm" className="tabular-nums">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {pageSizes.map((size) => (
                  <SelectItem key={size} value={String(size)}>
                    {size}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
        ) : null}
        <Pagination className="mx-0 w-auto">
          <PaginationContent>
            <PaginationItem>{previous}</PaginationItem>
            {pageWindow(page, pageCount).map((item) =>
              typeof item === "number" ? (
                <PaginationItem key={item}>
                  <Button
                    type="button"
                    size="icon"
                    variant={item === page ? "outline" : "ghost"}
                    aria-current={item === page ? "page" : undefined}
                    aria-label={`Página ${item}`}
                    onClick={() => onPageChange(item)}
                    className="tabular-nums"
                  >
                    {item}
                  </Button>
                </PaginationItem>
              ) : (
                <PaginationItem key={item}>
                  <PaginationEllipsis />
                </PaginationItem>
              ),
            )}
            <PaginationItem>{next}</PaginationItem>
          </PaginationContent>
        </Pagination>
      </div>
    </div>
  );
}
