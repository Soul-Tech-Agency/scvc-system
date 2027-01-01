"use client";

import { PackageCheck, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { DataTable, createDataTableColumnHelper } from "@/components/shared/data-table";
import { EmptyState } from "@/components/shared/empty-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { DateTime, Quantity } from "@/components/shared/formatted-values";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { useCan, useCanAny, useIsOwner } from "@/lib/account/active-company-context";
import { LOST_ANSWER_CODE } from "@/lib/api/register-key";
import { focusPageHeading } from "@/lib/focus-page-heading";
import { usePaginationParams } from "@/lib/list-params";
import { notify } from "@/lib/notify";
import { usePageError } from "@/lib/page-hold";
import { REGISTER_MOVEMENT } from "@/lib/permissions";
import { formatWeightKg } from "@/lib/units";

import { REFUSED_PER_PAGE, useRefusedTickets, useRepostLoad, type RefusedLoad } from "../api/refused-tickets";
import type { Ticket } from "../api/tickets";
import { ONLY_AN_OWNER_REOPENS, REOPEN_TO_POST, repostWarning } from "../lib/closed-month";
import { canBeCovered } from "../lib/do-not-post";
import { TICKETS_PATH, ticketHref } from "../lib/labels";
import { isManualTicket } from "../lib/manual-ticket";
import { isForbidden } from "../lib/page-errors";
import {
  REPOST_MANY_ACTIVE,
  answerOf,
  harvestNames,
  hasOlderLoad,
  lacksBalance,
  loadCountText,
  loadView,
  ownerText,
  productText,
  refusedText,
  ticketLink,
  waitsForStockText,
  type LoadView,
} from "../lib/refused-loads";
import { NOTE_HAS_PURCHASE, OWN_GRAIN_LEAVES, takesOwnGrain } from "../lib/ticket-view";
import { useCanUntieNote } from "../lib/use-can-untie-note";
import { RepostManyBar } from "./repost-many";
import { kilos, movementWord } from "./stock-dialogs";
import { DirectionBadge, ManualBadge } from "./ticket-badges";
import { SelectTicket, useTicketSelection } from "./without-harvest";

const REFUSED_TITLE = "Cargas recusadas pelo estoque";
const CLOSED_TITLE = "De mês fechado";
const TOUCH_LINK = "max-md:inline-flex max-md:min-h-11 max-md:items-center";
const REFUSED_CODES = {
  [LOST_ANSWER_CODE]: null,
  ticket_not_repostable: null,
  old_ticket_in_review: null,
  manual_ticket_harvest_closed: null,
  possible_duplicate: null,
  [NOTE_HAS_PURCHASE]: null,
  ticket_removed_at_scale: null,
  conflict: null,
  not_found: null,
};

const helper = createDataTableColumnHelper<RefusedLoad>();

function LoadCode({ ticket }: { ticket: Ticket }) {
  return (
    <TextLink href={ticketHref(ticket.id)} className={TOUCH_LINK}>
      {ticket.scale_code}
    </TextLink>
  );
}

function LoadMarks({ ticket }: { ticket: Ticket }) {
  return (
    <>
      <DirectionBadge direction={ticket.direction} />
      {isManualTicket(ticket) ? <ManualBadge /> : null}
    </>
  );
}

function LoadWeight({ ticket, className }: { ticket: Ticket; className?: string }) {
  return <Quantity value={ticket.final_weight_kg} unit="kg" base="kg" className={className} />;
}

function Reason({ ticket, view }: { ticket: Ticket; view: LoadView }) {
  return (
    <div className="flex flex-col items-start gap-1">
      <span>{refusedText(ticket)}</span>
      {view.text ? <span className="font-medium">{view.text}</span> : null}
      {view.link ? (
        <TextLink href={view.link.href} className={TOUCH_LINK}>
          {view.link.label}
        </TextLink>
      ) : null}
    </div>
  );
}

function Balance({ label, value }: { label: string; value: string | null }) {
  const negative = value?.startsWith("-") ?? false;
  return (
    <span className="flex flex-wrap items-center gap-x-1.5 md:justify-end">
      <span className="whitespace-nowrap text-muted-foreground">{label}</span>
      <span className={negative ? "inline-flex items-center gap-1 whitespace-nowrap text-warning" : "whitespace-nowrap"}>
        {negative ? (
          <>
            <TriangleAlert aria-hidden="true" className="size-4 shrink-0" />
            <span className="sr-only">negativo </span>
          </>
        ) : null}
        <Quantity value={value} unit="kg" base="kg" />
      </span>
    </span>
  );
}

function Balances({ load }: { load: RefusedLoad }) {
  const harvests = harvestNames(load);
  return (
    <div className="flex flex-col gap-0.5">
      <Balance label="Saldo hoje:" value={load.balance_kg} />
      <Balance label="Depois, só esta:" value={load.balance_after_kg} />
      {harvests.length > 0 ? (
        <span className="wrap-anywhere text-muted-foreground">
          {harvests.length > 1 ? "Várias safras" : harvests[0]}
        </span>
      ) : null}
    </div>
  );
}

function RepostNotice({ load, older }: { load: RefusedLoad; older: boolean }) {
  const { ticket, balance_kg: today, balance_after_kg: after } = load;
  const month = ticket.closed_month;
  const harvests = harvestNames(load);
  const leaves = ticket.direction === "outbound";
  const link = ticketLink(ticket);
  return (
    <div className="flex flex-col gap-2 text-sm">
      {today && after ? (
        <p>{`Saldo hoje: ${formatWeightKg(today)}. Depois, só com esta: ${formatWeightKg(after)}.`}</p>
      ) : null}
      {leaves && harvests.length > 1 ? <p>{`O grão sai nesta ordem: ${harvests.join(", ")}.`}</p> : null}
      {takesOwnGrain(ticket) ? <p>{OWN_GRAIN_LEAVES}</p> : null}
      {older ? <p>Há uma carga mais antiga deste dono e produto. Relance a mais antiga primeiro.</p> : null}
      {month ? <p>{repostWarning(month)}</p> : null}
      {month && lacksBalance(load) ? <p>Se ainda faltar saldo nesse dia, o estoque recusa de novo.</p> : null}
      <p>
        {`Já lançou esta carga à mão como ${leaves ? "saída" : "entrada"} no Estoque? Se sim, não relance${
          canBeCovered(ticket) ? ": use “Não lançar” no ticket" : ""
        }, senão ela conta duas vezes. `}
        <TextLink href={link.href} className="max-md:py-2">
          {link.label}
        </TextLink>
      </p>
    </div>
  );
}

function RefusedLoads() {
  const canRepost = useCan("ticket:update");
  const canSeeBalances = useCan("stock_balance:read");
  const canRegister = useCanAny(REGISTER_MOVEMENT);
  const canUntieNote = useCanUntieNote();
  const owner = useIsOwner();
  const { page, setPage } = usePaginationParams();
  const loads = useRefusedTickets(page);
  const error = usePageError(loads);
  const { waiting, post, follow } = useRepostLoad();
  const [asked, setAsked] = useState<RefusedLoad | null>(null);
  const [open, setOpen] = useState(false);
  const sent = useRef(false);
  const rows = loads.data?.data ?? [];
  const viewOf = (load: RefusedLoad) => loadView(load, waiting, canRegister, canUntieNote);
  const selection = useTicketSelection(
    rows.filter((load) => viewOf(load).canRepost).map((load) => load.ticket),
    REPOST_MANY_ACTIVE,
  );

  if (isForbidden(error)) return <ForbiddenState />;

  const sentLoad = waiting.at(0);
  const total = loads.data?.meta.total ?? 0;
  const toCorrect = rows.filter(({ ticket }) => !ticket.closed_month);
  const ofClosedMonth = loads.error ? [] : rows.filter(({ ticket }) => ticket.closed_month);

  const ask = (load: RefusedLoad) => {
    sent.current = false;
    setAsked(load);
    setOpen(true);
  };

  const repost = async ({ id, scale_code: code }: Ticket) => {
    const tell = (answer: Ticket | null) => {
      const { tone, text } = answerOf(code, answer);
      notify[tone](text);
    };
    const ticket = await post(id);
    sent.current = true;
    if (ticket.stock_status !== "requested") {
      tell(ticket);
      return;
    }
    notify.success(`Ticket ${code} enviado ao estoque.`);
    void follow(ticket).then((answer) => {
      if (answer !== undefined) tell(answer);
    });
  };

  const select = (ticket: Ticket) =>
    selection.active && selection.selectable.includes(ticket) ? (
      <SelectTicket ticket={ticket} selection={selection} />
    ) : null;

  const action = (load: RefusedLoad) =>
    canRepost && viewOf(load).canRepost ? (
      <Button
        type="button"
        variant="outline"
        className="max-md:w-full"
        aria-label={`Relançar o ticket ${load.ticket.scale_code}`}
        onClick={() => ask(load)}
      >
        Relançar
      </Button>
    ) : null;

  const columns = helper.columns([
    ...(selection.active
      ? [
          helper.display({
            id: "select",
            header: "Marcar",
            meta: { hiddenHeader: true },
            cell: (info) => select(info.row.original.ticket),
          }),
        ]
      : []),
    helper.display({
      id: "ticket",
      header: "Ticket",
      cell: (info) => {
        const { ticket } = info.row.original;
        return (
          <span className="flex flex-col items-start gap-1">
            <LoadCode ticket={ticket} />
            <DateTime value={ticket.second_weighing_at} className="xl:hidden" />
            <LoadMarks ticket={ticket} />
          </span>
        );
      },
    }),
    helper.display({
      id: "when",
      header: "Quando",
      meta: { align: "right", className: "max-xl:hidden" },
      cell: (info) => <DateTime value={info.row.original.ticket.second_weighing_at} />,
    }),
    helper.display({
      id: "grain",
      header: "Produto e dono",
      meta: { className: "min-w-32 whitespace-normal wrap-anywhere" },
      cell: (info) => (
        <span className="flex flex-col">
          <span>{productText(info.row.original.ticket)}</span>
          <span className="text-muted-foreground">{ownerText(info.row.original.ticket)}</span>
          <LoadWeight ticket={info.row.original.ticket} className="xl:hidden" />
        </span>
      ),
    }),
    helper.display({
      id: "weight",
      header: "Peso",
      meta: { align: "right", className: "max-xl:hidden" },
      cell: (info) => <LoadWeight ticket={info.row.original.ticket} />,
    }),
    helper.display({
      id: "reason",
      header: "Motivo",
      meta: { className: "whitespace-normal" },
      cell: (info) => <Reason ticket={info.row.original.ticket} view={viewOf(info.row.original)} />,
    }),
    ...(canSeeBalances
      ? [
          helper.display({
            id: "balance",
            header: "Saldo",
            meta: { align: "right", className: "whitespace-normal" },
            cell: (info) => <Balances load={info.row.original} />,
          }),
        ]
      : []),
    ...(canRepost
      ? [
          helper.display({
            id: "actions",
            header: "Ações",
            meta: { align: "right", hiddenHeader: true },
            cell: (info) => action(info.row.original),
          }),
        ]
      : []),
  ]);

  const table = (caption: string, data: RefusedLoad[] | undefined, last: boolean) => (
    <DataTable<RefusedLoad>
      caption={caption}
      columns={columns}
      data={data}
      total={last ? total : undefined}
      getRowId={(load) => load.ticket.id}
      isPending={loads.isPending}
      isFetching={loads.isFetching}
      error={loads.error}
      onRetry={() => void loads.refetch()}
      empty={
        last ? (
          <EmptyState
            icon={PackageCheck}
            title={sentLoad ? "Nenhuma outra carga recusada" : "Nenhuma carga recusada agora"}
            description={
              sentLoad
                ? waitsForStockText(sentLoad)
                : "Uma carga recém-relançada só volta aqui se o estoque recusar de novo. As excluídas na balança não aparecem aqui."
            }
            action={
              <Button asChild variant="outline">
                <Link href={`${TICKETS_PATH}?situacao=rejected&periodo=todos`}>Ver tickets</Link>
              </Button>
            }
          />
        ) : (
          <EmptyState
            icon={PackageCheck}
            title="Nenhuma carga para corrigir nesta página"
            description="As que aparecem são de mês fechado e estão abaixo."
          />
        )
      }
      pagination={
        last
          ? {
              page,
              perPage: REFUSED_PER_PAGE,
              onPageChange: setPage,
              onPerPageChange: () => undefined,
              pageSizes: [REFUSED_PER_PAGE],
            }
          : undefined
      }
      mobileRow={(load) => {
        const { ticket } = load;
        return (
          <div className="flex flex-col gap-2 text-sm">
            <div className="flex items-center justify-between gap-3">
              <span className="flex flex-wrap items-center gap-2">
                {select(ticket)}
                <LoadCode ticket={ticket} />
                <LoadMarks ticket={ticket} />
              </span>
              <DateTime value={ticket.second_weighing_at} className="text-muted-foreground" />
            </div>
            <span className="wrap-anywhere">
              {`${productText(ticket)} · ${ownerText(ticket)} · `}
              <LoadWeight ticket={ticket} />
            </span>
            <Reason ticket={ticket} view={viewOf(load)} />
            {canSeeBalances ? <Balances load={load} /> : null}
            {action(load)}
          </div>
        );
      }}
    />
  );

  return (
    <div className="flex flex-col">
      <PageHeader
        title={REFUSED_TITLE}
        count={total > 0 ? loadCountText(total) : undefined}
        breadcrumb={<PageBreadcrumb trail={[{ label: "Tickets", href: TICKETS_PATH }]} current="Cargas recusadas" />}
        description={
          rows.length > 0 ? (
            <>
              {canSeeBalances
                ? "“Depois, só esta” não soma as outras cargas. "
                : "Você não tem permissão para ver os saldos. "}
              {canRepost ? "Relance da mais antiga à mais nova." : "Peça a quem pode corrigir tickets para relançar."}
              {canRepost && total > page * REFUSED_PER_PAGE
                ? " Há cargas mais antigas na próxima página. Relance essas primeiro."
                : null}
            </>
          ) : undefined
        }
      />
      <RepostManyBar selection={selection} post={post} follow={follow} />
      {table(REFUSED_TITLE, loads.data ? toCorrect : undefined, ofClosedMonth.length === 0)}
      {ofClosedMonth.length > 0 ? (
        <section aria-labelledby="cargas-de-mes-fechado" className="mt-8 flex flex-col gap-4">
          <div className="flex flex-col gap-1">
            <h2 id="cargas-de-mes-fechado" className="text-lg font-semibold">
              {CLOSED_TITLE}
            </h2>
            <p className="text-sm text-muted-foreground">
              {`O estoque só recebe estas cargas depois que o mês for reaberto. ${
                owner ? REOPEN_TO_POST : ONLY_AN_OWNER_REOPENS
              }`}
            </p>
          </div>
          {table(`${REFUSED_TITLE}, ${CLOSED_TITLE.toLowerCase()}`, ofClosedMonth, true)}
        </section>
      ) : null}
      {asked ? (
        <ConfirmDialog
          open={open}
          onOpenChange={setOpen}
          variant="default"
          title={`Relançar o ticket ${asked.ticket.scale_code} no estoque?`}
          description={`Vai para o estoque: ${movementWord(asked.ticket)} de ${kilos(asked.ticket.final_weight_kg)} de ${productText(asked.ticket)} (${ownerText(asked.ticket)}).`}
          notice={<RepostNotice load={asked} older={hasOlderLoad(asked, rows)} />}
          confirmLabel="Relançar"
          pendingLabel="Relançando…"
          onConfirm={() => repost(asked.ticket)}
          blockingCodes={REFUSED_CODES}
          onCloseAutoFocus={(event) => {
            if (!sent.current) return;
            event.preventDefault();
            focusPageHeading();
          }}
        />
      ) : null}
    </div>
  );
}

export function RefusedLoadsPage() {
  return useCan("ticket:read") ? <RefusedLoads /> : <ForbiddenState />;
}
