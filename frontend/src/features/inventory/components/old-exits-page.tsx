"use client";

import type { RowData } from "@tanstack/react-table";
import { Info } from "lucide-react";
import { useQueryState } from "nuqs";
import { useId, type ReactNode } from "react";

import { DataTable, createDataTableColumnHelper, type DataTableProps } from "@/components/shared/data-table";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { LoadingState } from "@/components/shared/loading-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { useIsOwner } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatCalendarDate, formatCount } from "@/lib/formatters";
import { DEFAULT_PAGE_SIZE, parseAsPage } from "@/lib/list-params";
import { formatQuantity } from "@/lib/units";

import { useOldExits, type KeptOldExit, type OldExit, type OldExitBalance, type OldExits } from "../api/old-exits";
import { ownerText } from "../lib/labels";
import { OLD_EXITS_TITLE, changesText, keptText, placeText, wouldLeaveText } from "../lib/old-exits";
import { isForbidden } from "../lib/page-errors";

const TEXTS = {
  onlyShows: "Esta lista só mostra. Nenhuma saída foi mudada. Ainda não dá para mudar por aqui.",
  counting: "Contando as saídas…",
  changes: "Saídas que mudariam de safra",
  today: "Hoje",
  after: "Passaria a ser",
  balances: "O que muda em cada safra",
  allChanged: "Com todas mudadas. O total de cada dono não muda. Depois de mudar, confira a lista de novo.",
  kept: "Ficam como estão",
  reason: "Motivo",
  ticket: "Dia · Ticket",
  owner: "Dono · Produto",
};

const WRAPS = { className: "whitespace-normal wrap-anywhere" };

function ownerAndProduct(row: Pick<OldExit, "owner_id" | "owner_name" | "product_name">): string {
  return `${ownerText(row)} · ${row.product_name}`;
}

function DayAndTicket({ exit }: { exit: OldExit }) {
  return (
    <span className="tabular-nums">
      {`${formatCalendarDate(exit.day)} · `}
      <TextLink href={`/balanca/tickets/${exit.ticket_id}`}>{`Ticket ${exit.ticket_code}`}</TextLink>
    </span>
  );
}

function BeforeAndAfter({ balance }: { balance: OldExitBalance }) {
  const before = formatQuantity(balance.before, "sc");
  const after = formatQuantity(balance.after, "sc");
  return (
    <span className="tabular-nums">
      <span aria-hidden="true">{`${before} → ${after}`}</span>
      <span className="sr-only">{`de ${before} para ${after}`}</span>
    </span>
  );
}

const changeHelper = createDataTableColumnHelper<OldExit>();
const CHANGES = changeHelper.columns([
  changeHelper.display({ id: "ticket", header: TEXTS.ticket, cell: ({ row }) => <DayAndTicket exit={row.original} /> }),
  changeHelper.display({
    id: "owner",
    header: TEXTS.owner,
    meta: WRAPS,
    cell: ({ row }) => ownerAndProduct(row.original),
  }),
  changeHelper.display({ id: "today", header: TEXTS.today, meta: WRAPS, cell: ({ row }) => placeText(row.original) }),
  changeHelper.display({
    id: "after",
    header: TEXTS.after,
    meta: WRAPS,
    cell: ({ row }) => wouldLeaveText(row.original.would_leave),
  }),
]);

const balanceHelper = createDataTableColumnHelper<OldExitBalance>();
const BALANCES = balanceHelper.columns([
  balanceHelper.display({ id: "harvest", header: "Safra", meta: WRAPS, cell: ({ row }) => placeText(row.original) }),
  balanceHelper.display({
    id: "owner",
    header: TEXTS.owner,
    meta: WRAPS,
    cell: ({ row }) => ownerAndProduct(row.original),
  }),
  balanceHelper.display({
    id: "balance",
    header: "Saldo",
    meta: { align: "right" },
    cell: ({ row }) => <BeforeAndAfter balance={row.original} />,
  }),
]);

const keptHelper = createDataTableColumnHelper<KeptOldExit>();
const KEPT = keptHelper.columns([
  keptHelper.display({
    id: "ticket",
    header: TEXTS.ticket,
    cell: ({ row }) => <DayAndTicket exit={row.original.exit} />,
  }),
  keptHelper.display({
    id: "owner",
    header: TEXTS.owner,
    meta: WRAPS,
    cell: ({ row }) => ownerAndProduct(row.original.exit),
  }),
  keptHelper.display({ id: "today", header: TEXTS.today, meta: WRAPS, cell: ({ row }) => placeText(row.original.exit) }),
  keptHelper.display({ id: "reason", header: TEXTS.reason, meta: WRAPS, cell: ({ row }) => keptText(row.original) }),
]);

function Card({ children }: { children: ReactNode }) {
  return <div className="flex flex-col gap-1 wrap-anywhere">{children}</div>;
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  const headingId = useId();
  return (
    <section aria-labelledby={headingId} className="flex flex-col gap-3">
      <h2 id={headingId} className="text-lg font-semibold tracking-tight">
        {title}
      </h2>
      {children}
    </section>
  );
}

function PagedTable<TData extends RowData>({
  param,
  rows,
  ...table
}: Pick<DataTableProps<TData>, "caption" | "columns" | "getRowId" | "mobileRow"> & {
  param: string;
  rows: readonly TData[];
}) {
  const [page, setPage] = useQueryState(param, parseAsPage.withDefault(1));
  return (
    <DataTable<TData>
      {...table}
      data={rows.slice((page - 1) * DEFAULT_PAGE_SIZE, page * DEFAULT_PAGE_SIZE)}
      total={rows.length}
      isPending={false}
      empty={null}
      pagination={{
        page,
        perPage: DEFAULT_PAGE_SIZE,
        pageSizes: [DEFAULT_PAGE_SIZE],
        onPageChange: (next) => void setPage(next),
        onPerPageChange: () => undefined,
      }}
    />
  );
}

function OnlyOldest({ shown, count }: { shown: number; count: number }) {
  if (count <= shown) return null;
  return <p className="text-sm text-muted-foreground">{`Mostrando as ${formatCount(shown)} mais antigas.`}</p>;
}

function Report({ report }: { report: OldExits }) {
  const { change_count: changeCount, changes, balances, kept_count: keptCount, kept: staying } = report;
  return (
    <>
      {changeCount > 0 ? (
        <>
          <Section title={changesText(changeCount)}>
            <PagedTable<OldExit>
              param="pagina"
              caption={TEXTS.changes}
              columns={CHANGES}
              rows={changes}
              getRowId={(exit) => exit.movement_id}
              mobileRow={(exit) => (
                <Card>
                  <DayAndTicket exit={exit} />
                  <span>{ownerAndProduct(exit)}</span>
                  <span>{`${TEXTS.today}: ${placeText(exit)}`}</span>
                  <span>{`${TEXTS.after}: ${wouldLeaveText(exit.would_leave)}`}</span>
                </Card>
              )}
            />
            <OnlyOldest shown={changes.length} count={changeCount} />
          </Section>
          <Section title={TEXTS.balances}>
            <p>{TEXTS.allChanged}</p>
            <PagedTable<OldExitBalance>
              param="pagina_saldos"
              caption={TEXTS.balances}
              columns={BALANCES}
              rows={balances}
              getRowId={(row) => [row.product_id, row.owner_id, row.harvest_id].join(":")}
              mobileRow={(row) => (
                <Card>
                  <span className="font-medium">{placeText(row)}</span>
                  <span>{ownerAndProduct(row)}</span>
                  <BeforeAndAfter balance={row} />
                </Card>
              )}
            />
          </Section>
        </>
      ) : null}
      {keptCount > 0 ? (
        <Section title={`${TEXTS.kept} (${formatCount(keptCount)})`}>
          <PagedTable<KeptOldExit>
            param="pagina_ficam"
            caption={TEXTS.kept}
            columns={KEPT}
            rows={staying}
            getRowId={({ exit }) => exit.movement_id}
            mobileRow={(row) => (
              <Card>
                <DayAndTicket exit={row.exit} />
                <span>{ownerAndProduct(row.exit)}</span>
                <span>{`${TEXTS.today}: ${placeText(row.exit)}`}</span>
                <span>{keptText(row)}</span>
              </Card>
            )}
          />
          <OnlyOldest shown={staying.length} count={keptCount} />
        </Section>
      ) : null}
    </>
  );
}

function OldExitsList() {
  const { data, error, refetch } = useOldExits();
  if (isForbidden(error)) return <ForbiddenState />;
  return (
    <div className="flex flex-col">
      <PageHeader
        title={OLD_EXITS_TITLE}
        breadcrumb={<PageBreadcrumb trail={[{ label: "Safras", href: "/estoque/safras" }]} current={OLD_EXITS_TITLE} />}
      />
      <div className="flex flex-col gap-8">
        <Alert variant="info" role="status">
          <Info aria-hidden="true" />
          <AlertDescription>{TEXTS.onlyShows}</AlertDescription>
        </Alert>
        <p role="status" className={error || data?.change_count ? "sr-only" : undefined}>
          {error ? null : data ? changesText(data.change_count) : TEXTS.counting}
        </p>
        {error ? (
          <ErrorAlert message={errorMessage(error)} onRetry={() => void refetch()} />
        ) : data ? (
          <Report report={data} />
        ) : (
          <LoadingState rows={4} mobileRows={3} />
        )}
      </div>
    </div>
  );
}

export function OldExitsPage() {
  return useIsOwner() ? <OldExitsList /> : <ForbiddenState />;
}
