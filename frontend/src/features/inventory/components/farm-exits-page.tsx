"use client";

import { Truck, Undo2 } from "lucide-react";
import { Fragment, useId, useState } from "react";

import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { Quantity } from "@/components/shared/formatted-values";
import { LoadingState } from "@/components/shared/loading-state";
import { PageHeader } from "@/components/shared/page-header";
import { PeriodFilter } from "@/components/shared/period-filter";
import { StatusBadge } from "@/components/shared/status-badge";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatCount } from "@/lib/formatters";
import { todayInBrasilia, usePeriodParams } from "@/lib/period";
import type { GrainMerchantExitLine, GrainMerchantExits } from "@/lib/records/farm-exits";

import { useFarmExits } from "../api/farm-exits";
import { isForbidden } from "../lib/page-errors";

const DEFAULT_PERIOD = "30d";
const NOTHING_LEFT = "Nenhuma saída neste período.";
const TEXTS = {
  title: "Saídas na cerealista",
  description: "Só para conferência: nada foi lançado na fazenda.",
  noLink: "Nenhuma cerealista vinculada.",
  noLinkHelp:
    "Quando uma cerealista vincular o cadastro da fazenda, as saídas do grão que está guardado lá aparecem aqui.",
  whoLinks: 'Quem cria o vínculo é o dono da cerealista, em "Dados da companhia".',
  partnerRemoved: "O cadastro da fazenda na cerealista foi removido.",
  longerPeriod: "Escolha um período maior para ver as anteriores.",
  more: "Mostrando as 100 saídas mais recentes. Escolha um período menor para ver as outras e o total.",
  error: "Não foi possível carregar as saídas na cerealista.",
};

function sourceText({ by_ticket, ticket_code }: GrainMerchantExitLine): string {
  if (!by_ticket) return "Retirada sem ticket";
  return ticket_code === null ? "Por ticket" : `Ticket ${ticket_code}`;
}

function Source({ line }: { line: GrainMerchantExitLine }) {
  return (
    <span className="flex flex-wrap items-center gap-2 wrap-anywhere">
      {sourceText(line)}
      {line.undone ? <StatusBadge variant="secondary" icon={Undo2} label="Desfeita" /> : null}
    </span>
  );
}

function Weight({ grams, undone = false }: { grams: number; undone?: boolean }) {
  return (
    <Quantity value={grams} unit="kg" also="sc" layout="inline" className={undone ? "text-muted-foreground" : undefined} />
  );
}

const helper = createDataTableColumnHelper<GrainMerchantExitLine>();
const COLUMNS = helper.columns([
  helper.display({ id: "day", header: "Dia", cell: ({ row }) => formatCalendarDate(row.original.day) }),
  helper.display({
    id: "product",
    header: "Produto",
    meta: { className: "whitespace-normal wrap-anywhere" },
    cell: ({ row }) => row.original.product_name,
  }),
  helper.display({
    id: "ticket",
    header: "Ticket",
    meta: { className: "whitespace-normal" },
    cell: ({ row }) => <Source line={row.original} />,
  }),
  helper.display({
    id: "weight",
    header: "Peso",
    meta: { align: "right" },
    cell: ({ row }) => <Weight grams={row.original.quantity} undone={row.original.undone} />,
  }),
]);

function Total({ lines }: { lines: readonly GrainMerchantExitLine[] }) {
  const totals = new Map<string, number>();
  for (const { product_name, quantity, undone } of lines) {
    if (!undone) totals.set(product_name, (totals.get(product_name) ?? 0) + quantity);
  }
  if (totals.size === 0) return null;
  return (
    <p className="font-medium wrap-anywhere">
      {"Total do período: "}
      {[...totals].map(([product, grams], position) => (
        <Fragment key={product}>
          {position > 0 ? " · " : null}
          {product} <Weight grams={grams} />
        </Fragment>
      ))}
    </p>
  );
}

function MerchantExits({ merchant, isFetching }: { merchant: GrainMerchantExits; isFetching: boolean }) {
  const headingId = useId();
  const { name, status, lines, more } = merchant;
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold tracking-tight wrap-anywhere">
        {name}
      </h2>
      {status === "ok" ? (
        <>
          <DataTable<GrainMerchantExitLine>
            caption={`Saídas em ${name}`}
            columns={COLUMNS}
            data={lines}
            getRowId={(line) => String(lines.indexOf(line))}
            isPending={false}
            isFetching={isFetching}
            empty={<p className="p-4">{`${NOTHING_LEFT} ${TEXTS.longerPeriod}`}</p>}
            mobileRow={(line) => (
              <div className="flex flex-col gap-1">
                <span className="font-medium wrap-anywhere">{`${formatCalendarDate(line.day)} · ${line.product_name}`}</span>
                <Weight grams={line.quantity} undone={line.undone} />
                <Source line={line} />
              </div>
            )}
          />
          {more ? <p className="text-sm text-muted-foreground">{TEXTS.more}</p> : <Total lines={lines} />}
        </>
      ) : (
        <p className="wrap-anywhere">
          {status === "partner_removed"
            ? TEXTS.partnerRemoved
            : `Para ver as saídas em ${name}, peça acesso ao dono.`}
        </p>
      )}
    </section>
  );
}

function countText(merchants: readonly GrainMerchantExits[]): string | null {
  const readable = merchants.filter(({ status }) => status === "ok");
  if (readable.length === 0) return null;
  const count = readable.reduce((sum, { lines }) => sum + lines.length, 0);
  if (count === 0) return NOTHING_LEFT;
  const exits = count === 1 ? "1 saída" : `${formatCount(count)} saídas`;
  return `${readable.some(({ more }) => more) ? `Mais de ${exits}` : exits} no período.`;
}

function FarmExits() {
  const isOwner = useIsOwner();
  const [today] = useState(() => todayInBrasilia());
  const [changed, setChanged] = useState(false);
  const period = usePeriodParams({ defaultPreset: DEFAULT_PERIOD });
  const exits = useFarmExits(period.apiParams(today));
  const { data: merchants, isPending, isPlaceholderData } = exits;

  if (isForbidden(exits.error)) return <ForbiddenState />;
  return (
    <div className="flex flex-col">
      <PageHeader title={TEXTS.title} description={TEXTS.description} />
      {merchants?.length === 0 ? (
        <EmptyState
          icon={Truck}
          title={TEXTS.noLink}
          description={isOwner ? `${TEXTS.noLinkHelp} ${TEXTS.whoLinks}` : TEXTS.noLinkHelp}
        />
      ) : (
        <div className="flex flex-col gap-6">
          <div>
            <PeriodFilter
              value={period.value}
              active={period.value.preset !== DEFAULT_PERIOD}
              onChange={(next) => {
                setChanged(true);
                period.setValue(next);
              }}
            />
          </div>
          <p role="status" className="sr-only">
            {changed && merchants && !isPlaceholderData ? countText(merchants) : null}
          </p>
          {merchants?.map((merchant, position) => (
            <MerchantExits key={position} merchant={merchant} isFetching={isPlaceholderData} />
          ))}
          {isPending ? <LoadingState rows={4} mobileRows={3} /> : null}
          {!merchants && !isPending ? <ErrorAlert message={TEXTS.error} onRetry={() => void exits.refetch()} /> : null}
        </div>
      )}
    </div>
  );
}

export function FarmExitsPage() {
  return useCan("movement:read") ? <FarmExits /> : <ForbiddenState />;
}
