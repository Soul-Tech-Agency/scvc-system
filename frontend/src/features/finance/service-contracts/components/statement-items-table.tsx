"use client";

import { MinusCircle } from "lucide-react";
import { useState, type ReactNode } from "react";

import { DataTablePagination } from "@/components/shared/data-table-pagination";
import { DateTime, Money } from "@/components/shared/formatted-values";
import { Button } from "@/components/ui/button";
import { Table, TableBody, TableCell, TableFooter, TableHead, TableHeader, TableRow } from "@/components/ui/table";
import { formatMoney } from "@/lib/formatters";
import { formatQuantity } from "@/lib/units";

import type { StatementItem } from "../api/types";
import { decimalText, moistureText, serviceLabel, tonsText } from "../lib/names";
import { TicketCode } from "./ticket-parts";

export const ITEMS_TEXTS = {
  ticketTotal: "Total do ticket",
  total: "Total da medição",
  note: "Os valores são calculados com o peso em gramas. Os sacas na tela são arredondados.",
  noPoints: "sem pontos",
  removed: "Ticket removido",
};

export type TicketGroup = {
  ticketId: string;
  scaleCode: string | null;
  weighedAt: string | null;
  grams: number;
  moisture: string | null;
  points: string | null;
  items: StatementItem[];
  total: number;
};

export function groupItems(items: readonly StatementItem[]): TicketGroup[] {
  const groups = new Map<string, TicketGroup>();
  for (const item of items) {
    const group = groups.get(item.ticket_id) ?? {
      ticketId: item.ticket_id,
      scaleCode: item.scale_code || null,
      weighedAt: item.second_weighing_at || null,
      grams: item.basis_weight_grams,
      moisture: null,
      points: null,
      items: [],
      total: 0,
    };
    if (item.measured_moisture !== null) group.moisture = item.measured_moisture;
    if (item.moisture_points !== null) group.points = item.moisture_points;
    group.items.push(item);
    group.total += item.value;
    groups.set(item.ticket_id, group);
  }
  return [...groups.values()];
}

export function billedGrams(items: readonly StatementItem[]): number {
  return groupItems(items).reduce((sum, group) => sum + group.grams, 0);
}

export function workedOut(item: StatementItem): string {
  const price = formatMoney(item.price);
  if (item.pricing === "per_ton") return `${tonsText(item.basis_weight_grams)} × ${price}`;
  const sacks = formatQuantity(item.basis_weight_grams, "sc");
  if (item.pricing === "per_sack_per_moisture_point") {
    return `${sacks} × ${decimalText(item.moisture_points ?? "0")} pontos × ${price}`;
  }
  return `${sacks} × ${price}`;
}

function pointsLine(points: string | null): string | null {
  if (points === null) return null;
  return /[1-9]/.test(points) ? `${decimalText(points)} pontos` : ITEMS_TEXTS.noPoints;
}

function ServiceValue({ item }: { item: StatementItem | undefined }) {
  if (!item) return <span aria-hidden="true">—</span>;
  return (
    <span className="flex flex-col items-end">
      <Money value={item.value} />
      <span className="text-sm text-muted-foreground tabular-nums">{workedOut(item)}</span>
    </span>
  );
}

export function StatementItemsTable({
  items,
  total,
  caption,
  serviceTypes,
  showMoisture,
  canTickets,
  newTab = false,
  pageSize,
  marks,
  action,
}: {
  items: readonly StatementItem[];
  total: number;
  caption: string;
  serviceTypes: readonly string[];
  showMoisture: boolean;
  canTickets: boolean;
  newTab?: boolean;
  pageSize?: number;
  marks?: (ticketId: string) => ReactNode;
  action?: (group: TicketGroup) => ReactNode;
}) {
  const groups = groupItems(items);
  const [page, setPage] = useState(1);
  const shown = pageSize ? groups.slice((page - 1) * pageSize, page * pageSize) : groups;
  const grams = groups.reduce((sum, group) => sum + group.grams, 0);

  const code = (group: TicketGroup, className?: string) =>
    group.scaleCode ? (
      <TicketCode id={group.ticketId} code={group.scaleCode} canOpen={canTickets} newTab={newTab} className={className} />
    ) : (
      <span>{ITEMS_TEXTS.removed}</span>
    );

  return (
    <div className="flex flex-col gap-3">
      <div className="rounded-lg border max-md:hidden">
        <Table>
          <caption className="sr-only">{caption}</caption>
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead>Ticket</TableHead>
              <TableHead className="max-xl:hidden">Pesagem</TableHead>
              <TableHead className="text-right">Peso</TableHead>
              {showMoisture ? <TableHead>Umidade</TableHead> : null}
              {serviceTypes.map((type) => (
                <TableHead key={type} className="text-right">
                  {serviceLabel(type)}
                </TableHead>
              ))}
              <TableHead className="text-right">{ITEMS_TEXTS.ticketTotal}</TableHead>
              {action ? (
                <TableHead>
                  <span className="sr-only">Ações</span>
                </TableHead>
              ) : null}
            </TableRow>
          </TableHeader>
          <TableBody>
            {shown.map((group) => (
              <TableRow key={group.ticketId}>
                <TableCell>
                  <span className="flex flex-col items-start gap-1">
                    {code(group)}
                    <span className="text-sm text-muted-foreground xl:hidden">
                      <DateTime value={group.weighedAt} />
                    </span>
                    {marks?.(group.ticketId)}
                  </span>
                </TableCell>
                <TableCell className="max-xl:hidden">
                  <DateTime value={group.weighedAt} />
                </TableCell>
                <TableCell className="text-right">
                  <span className="flex flex-col items-end tabular-nums">
                    <span>{formatQuantity(group.grams, "kg")}</span>
                    <span className="text-muted-foreground">{formatQuantity(group.grams, "sc")}</span>
                  </span>
                </TableCell>
                {showMoisture ? (
                  <TableCell>
                    <span className="flex flex-col tabular-nums">
                      <span>{group.moisture ? moistureText(group.moisture) : "—"}</span>
                      {pointsLine(group.points) ? <span className="text-sm text-muted-foreground">{pointsLine(group.points)}</span> : null}
                    </span>
                  </TableCell>
                ) : null}
                {serviceTypes.map((type) => (
                  <TableCell key={type} className="text-right">
                    <ServiceValue item={group.items.find((item) => item.service_type === type)} />
                  </TableCell>
                ))}
                <TableCell className="text-right">
                  <Money value={group.total} />
                </TableCell>
                {action ? <TableCell className="text-right">{action(group)}</TableCell> : null}
              </TableRow>
            ))}
          </TableBody>
          <TableFooter>
            <TableRow>
              <TableCell colSpan={2 + (showMoisture ? 1 : 0)} className="max-xl:hidden">
                {ITEMS_TEXTS.total}
              </TableCell>
              <TableCell className="xl:hidden">{ITEMS_TEXTS.total}</TableCell>
              <TableCell className="text-right tabular-nums max-xl:hidden" />
              <TableCell colSpan={serviceTypes.length} className="text-right tabular-nums">
                {formatQuantity(grams, "sc")}
              </TableCell>
              <TableCell className="text-right">
                <Money value={total} />
              </TableCell>
              {action ? <TableCell /> : null}
            </TableRow>
          </TableFooter>
        </Table>
      </div>
      <ul className="divide-y rounded-lg border md:hidden">
        {shown.map((group) => (
          <li key={group.ticketId} className="flex flex-col gap-1 p-3">
            <div className="flex items-start justify-between gap-2">
              <span className="flex flex-wrap items-center gap-2">
                {code(group, "min-h-11 pt-2.5")}
                <DateTime value={group.weighedAt} className="text-sm" />
              </span>
              {action ? action(group) : null}
            </div>
            {marks?.(group.ticketId)}
            <span className="text-sm tabular-nums">{`${formatQuantity(group.grams, "kg")} · ${formatQuantity(group.grams, "sc")}`}</span>
            {showMoisture && group.moisture ? (
              <span className="text-sm tabular-nums">
                {[moistureText(group.moisture), pointsLine(group.points)].filter(Boolean).join(" · ")}
              </span>
            ) : null}
            {group.items.map((item) => (
              <span key={item.service_type} className="flex justify-between gap-2 text-sm">
                <span>{`${serviceLabel(item.service_type)}: ${workedOut(item)}`}</span>
                <Money value={item.value} />
              </span>
            ))}
            <span className="flex justify-between gap-2 font-medium">
              <span>{ITEMS_TEXTS.ticketTotal}</span>
              <Money value={group.total} />
            </span>
          </li>
        ))}
        <li className="flex justify-between gap-2 p-3 font-medium">
          <span>{`${ITEMS_TEXTS.total} · ${formatQuantity(grams, "sc")}`}</span>
          <Money value={total} />
        </li>
      </ul>
      <p className="text-sm text-muted-foreground">{ITEMS_TEXTS.note}</p>
      {pageSize && groups.length > pageSize ? (
        <DataTablePagination
          page={page}
          perPage={pageSize}
          total={groups.length}
          pageSizes={[pageSize]}
          onPageChange={setPage}
          onPerPageChange={() => undefined}
        />
      ) : null}
    </div>
  );
}

export function TakeOutButton({ code, onClick }: { code: string; onClick: () => void }) {
  return (
    <Button type="button" variant="ghost" size="icon" aria-label={`Tirar o ticket ${code} da medição`} onClick={onClick} className="max-md:size-11">
      <MinusCircle aria-hidden="true" />
    </Button>
  );
}
