"use client";

import { ChevronRight, Handshake } from "lucide-react";
import Link from "next/link";

import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Money } from "@/components/shared/formatted-values";
import { NotAvailableState } from "@/components/shared/not-available-state";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { useCanAny } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, toCalendarDate } from "@/lib/formatters";
import { useMediaQuery } from "@/lib/use-media-query";
import { cn } from "@/lib/utils";

import {
  useShareholderAccess,
  useShareholderPositions,
  type ShareholderPositionSummary,
} from "../api/shareholder-positions";
import { isForbidden } from "../lib/page-errors";
import { SHAREHOLDER_TEXTS, partnerNameOf, shareholderPositionPath } from "../lib/shareholder-texts";
import { ShareholderNetCell } from "./shareholder-net";

const t = SHAREHOLDER_TEXTS;

function linkName(row: ShareholderPositionSummary): string {
  return `Ver a posição de ${partnerNameOf(row.partner_name)}`;
}

function OwesCell({ row }: { row: ShareholderPositionSummary }) {
  return (
    <span className="inline-flex flex-col items-end max-md:items-start">
      <Money value={row.shareholder_owes_total} />
      {row.grain_value_missing ? (
        <span className="text-sm text-muted-foreground">{t.withoutGrainValue}</span>
      ) : null}
    </span>
  );
}

function PositionsTable({ rows }: { rows: ShareholderPositionSummary[] }) {
  return (
    <Table>
      <TableHeader>
        <TableRow>
          <TableHead scope="col">{t.partner}</TableHead>
          <TableHead scope="col" className="text-right">
            {t.companyOwes}
          </TableHead>
          <TableHead scope="col" className="text-right">
            {t.shareholderOwes}
          </TableHead>
          <TableHead scope="col" className="text-right">
            {t.net}
          </TableHead>
          <TableHead scope="col">
            <span className="sr-only">{t.partner}</span>
          </TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row) => (
          <TableRow key={row.partner_id} className="relative">
            <TableCell className="whitespace-normal">
              <Link
                href={shareholderPositionPath(row.partner_id)}
                aria-label={linkName(row)}
                className="font-medium underline-offset-4 after:absolute after:inset-0 hover:underline focus-visible:outline-2 focus-visible:outline-ring"
              >
                {partnerNameOf(row.partner_name)}
              </Link>
            </TableCell>
            <TableCell className="text-right align-top">
              <Money value={row.company_owes_total} />
            </TableCell>
            <TableCell className="text-right align-top">
              <OwesCell row={row} />
            </TableCell>
            <TableCell className="text-right align-top">
              <ShareholderNetCell
                net={row.net}
                partnerName={row.partner_name}
                grainValueMissing={row.grain_value_missing}
              />
            </TableCell>
            <TableCell className="w-8 align-top">
              <ChevronRight aria-hidden="true" className="size-4 text-muted-foreground" />
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

function PositionsRows({ rows }: { rows: ShareholderPositionSummary[] }) {
  return (
    <ul className="flex flex-col divide-y rounded-md border">
      {rows.map((row) => (
        <li key={row.partner_id} className="relative flex min-h-14 items-start gap-3 p-4">
          <div className="flex min-w-0 flex-1 flex-col gap-2">
            <h2 className="font-medium wrap-anywhere">
              <Link
                href={shareholderPositionPath(row.partner_id)}
                aria-label={linkName(row)}
                className="after:absolute after:inset-0 focus-visible:outline-2 focus-visible:outline-ring"
              >
                {partnerNameOf(row.partner_name)}
              </Link>
            </h2>
            <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1 text-sm">
              <dt className="text-muted-foreground">{t.companyOwes}</dt>
              <dd className="text-right">
                <Money value={row.company_owes_total} />
              </dd>
              <dt className="text-muted-foreground">{t.shareholderOwes}</dt>
              <dd className="flex justify-end text-right">
                <OwesCell row={row} />
              </dd>
              <dt className="text-muted-foreground">{t.net}</dt>
              <dd className="flex justify-end text-right">
                <ShareholderNetCell
                  net={row.net}
                  partnerName={row.partner_name}
                  grainValueMissing={row.grain_value_missing}
                />
              </dd>
            </dl>
          </div>
          <ChevronRight aria-hidden="true" className="mt-1 size-4 shrink-0 text-muted-foreground" />
        </li>
      ))}
    </ul>
  );
}

function ListSkeleton({ rows }: { rows: number }) {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-3">
      <span className="sr-only">Carregando…</span>
      {Array.from({ length: rows }, (_, index) => (
        <Skeleton key={index} className="h-12" />
      ))}
    </div>
  );
}

function EmptyPositions() {
  const canOpenSettings = useCanAny(["sale:read", "withdrawal:read"]);
  return (
    <EmptyState
      icon={Handshake}
      title={t.emptyTitle}
      description={t.emptyText}
      action={
        canOpenSettings ? (
          <Button asChild variant="outline">
            <Link href={t.settingsPath}>{t.openSettings}</Link>
          </Button>
        ) : undefined
      }
    />
  );
}

function PositionsContent() {
  const query = useShareholderPositions();
  const isDesktop = useMediaQuery("(min-width: 768px)", true);

  if (isForbidden(query.error)) return <ForbiddenState />;

  const header = <PageHeader title={t.listTitle} description={t.listDescription} />;

  if (query.isPending) {
    return (
      <>
        {header}
        <ListSkeleton rows={isDesktop ? 3 : 5} />
      </>
    );
  }
  if (query.isError) {
    return (
      <>
        {header}
        <ErrorAlert message={errorMessage(query.error)} onRetry={() => void query.refetch()} />
      </>
    );
  }
  const rows = query.data;
  if (rows.length === 0) {
    return (
      <>
        {header}
        <EmptyPositions />
      </>
    );
  }
  const today = formatCalendarDate(toCalendarDate(new Date(query.dataUpdatedAt)));
  return (
    <>
      {header}
      <div
        aria-busy={query.isFetching || undefined}
        className={cn("flex flex-col gap-3", query.isFetching && "opacity-60")}
      >
        {isDesktop ? <PositionsTable rows={rows} /> : <PositionsRows rows={rows} />}
        <p className="text-sm text-muted-foreground">
          {`Valores até hoje, ${today}. O grão que o sócio deve entra pelo preço de referência.`}
        </p>
      </div>
    </>
  );
}

export function ShareholderPositionsPage() {
  const access = useShareholderAccess();
  if (!access.isGrainMerchant) return <NotAvailableState />;
  if (!access.canRead) return <ForbiddenState />;
  return (
    <div className="mx-auto w-full max-w-5xl">
      <PositionsContent />
    </div>
  );
}
