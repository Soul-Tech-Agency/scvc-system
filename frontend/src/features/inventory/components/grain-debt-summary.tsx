"use client";

import { CircleAlert, TriangleAlert } from "lucide-react";

import { Quantity } from "@/components/shared/formatted-values";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import {
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useMediaQuery } from "@/lib/use-media-query";
import type { QuantityUnit } from "@/lib/units";

import { useGrainDebtSummary, type GrainDebtSummaryRow } from "../api/grain-debts";
import { GRAIN_DEBT_TEXTS, debtUnit, negativeTotalText } from "../lib/grain-debts";

const DESKTOP_QUERY = "(min-width: 768px)";

function SummaryQuantity({ value, unit }: { value: number; unit: QuantityUnit | null }) {
  if (unit === null) return <span className="tabular-nums">{value}</span>;
  return <Quantity value={value} unit={unit} also={unit === "sc" ? "kg" : undefined} layout="inline" abbr={unit === "sc"} />;
}

function SystemTotal({ row }: { row: GrainDebtSummaryRow }) {
  const unit = debtUnit(row);
  if (row.system_total_quantity >= 0) {
    return <SummaryQuantity value={row.system_total_quantity} unit={unit} />;
  }
  return (
    <span className="inline-flex items-center gap-1 text-warning">
      <TriangleAlert aria-hidden="true" className="size-4 shrink-0" />
      <span className="sr-only">{GRAIN_DEBT_TEXTS.negativeHidden} </span>
      <SummaryQuantity value={row.system_total_quantity} unit={unit} />
    </span>
  );
}

export function NegativeTotalAlerts({ rows }: { rows: readonly GrainDebtSummaryRow[] }) {
  const negatives = rows.filter((row) => row.system_total_quantity < 0);
  if (negatives.length === 0) return null;
  return (
    <div className="flex flex-col gap-2">
      {negatives.map((row) => (
        <Alert key={row.product_id} variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>
            {negativeTotalText(row.product_name, row.system_total_quantity, debtUnit(row) ?? "un")}
          </AlertDescription>
        </Alert>
      ))}
    </div>
  );
}

function SummarySkeleton() {
  return (
    <div className="flex flex-col gap-2" aria-hidden="true">
      <Skeleton className="h-8 w-full" />
      <Skeleton className="h-8 w-full" />
    </div>
  );
}

function SummaryTable({ rows }: { rows: readonly GrainDebtSummaryRow[] }) {
  return (
    <Table>
      <TableCaption className="sr-only">{GRAIN_DEBT_TEXTS.summaryCaption}</TableCaption>
      <TableHeader>
        <TableRow>
          <TableHead>Produto</TableHead>
          <TableHead className="text-right">Devido em aberto</TableHead>
          <TableHead className="text-right">Estoque total no sistema</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {rows.map((row) => (
          <TableRow key={row.product_id}>
            <TableCell className="font-medium">{row.product_name}</TableCell>
            <TableCell className="text-right tabular-nums">
              <SummaryQuantity value={row.open_quantity} unit={debtUnit(row)} />
            </TableCell>
            <TableCell className="text-right tabular-nums">
              <SystemTotal row={row} />
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  );
}

function SummaryBlocks({ rows }: { rows: readonly GrainDebtSummaryRow[] }) {
  return (
    <ul aria-label={GRAIN_DEBT_TEXTS.summaryCaption} className="flex flex-col gap-3">
      {rows.map((row) => (
        <li key={row.product_id} className="rounded-lg border p-3">
          <h3 className="font-medium">{row.product_name}</h3>
          <dl className="mt-2 flex flex-col gap-1 text-sm">
            <div className="flex justify-between gap-3">
              <dt className="text-muted-foreground">Devido em aberto</dt>
              <dd className="text-right">
                <SummaryQuantity value={row.open_quantity} unit={debtUnit(row)} />
              </dd>
            </div>
            <div className="flex justify-between gap-3">
              <dt className="text-muted-foreground">Estoque total no sistema</dt>
              <dd className="text-right">
                <SystemTotal row={row} />
              </dd>
            </div>
          </dl>
        </li>
      ))}
    </ul>
  );
}

export function GrainDebtSummary() {
  const summary = useGrainDebtSummary();
  const desktop = useMediaQuery(DESKTOP_QUERY, true);

  if (summary.isPending) {
    return (
      <section aria-labelledby="por-produto" aria-busy="true" className="flex flex-col gap-2">
        <h2 id="por-produto" className="text-lg font-semibold tracking-tight">
          {GRAIN_DEBT_TEXTS.summaryHeading}
        </h2>
        <SummarySkeleton />
      </section>
    );
  }
  if (!summary.data) {
    return (
      <Alert variant="destructive" role="status">
        <CircleAlert aria-hidden="true" />
        <AlertDescription className="flex flex-wrap items-center gap-3">
          <span>{GRAIN_DEBT_TEXTS.summaryError}</span>
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="text-foreground max-md:h-11"
            onClick={() => void summary.refetch()}
          >
            {GRAIN_DEBT_TEXTS.retry}
          </Button>
        </AlertDescription>
      </Alert>
    );
  }
  const rows = summary.data;
  if (rows.length === 0) return null;
  return (
    <div className="flex flex-col gap-4">
      <NegativeTotalAlerts rows={rows} />
      <section aria-labelledby="por-produto" className="flex flex-col gap-2">
        <h2 id="por-produto" className="text-lg font-semibold tracking-tight">
          {GRAIN_DEBT_TEXTS.summaryHeading}
        </h2>
        {desktop ? <SummaryTable rows={rows} /> : <SummaryBlocks rows={rows} />}
      </section>
    </div>
  );
}
