"use client";

import { Printer } from "lucide-react";
import { useRouter } from "next/navigation";
import Link from "next/link";
import { useRef, useState, type ReactNode } from "react";

import { DocumentTitle } from "@/components/shared/document-title";
import { ErrorAlert } from "@/components/shared/error-state";
import { ForbiddenState } from "@/components/shared/forbidden-state";
import { NotFoundState } from "@/components/shared/not-found-state";
import { PageBreadcrumb } from "@/components/shared/page-breadcrumb";
import { PageHeader } from "@/components/shared/page-header";
import { Button } from "@/components/ui/button";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage } from "@/lib/api/api-error";
import { formatDateTime } from "@/lib/formatters";
import { usePageError } from "@/lib/page-hold";
import { purchaseHref } from "@/lib/routes";

import { isManualTicket, manualOf } from "../lib/manual-ticket";
import { useTiedNote, type PurchaseOfNote } from "../api/ticket-note";
import type { Ticket } from "../api/tickets";
import {
  EX_MEMBER,
  TICKETS_PATH,
  UNDO_FIRST,
  auditHref,
  correctionHref,
  isInStock,
  situationOf,
  type Situation,
} from "../lib/labels";
import { isForbidden, isNotFound } from "../lib/page-errors";
import { isGrainTicket, participantOf } from "../lib/ticket-view";
import { settledText, useWaitedTicket } from "../lib/use-waited-ticket";
import { ActionsMenu, type MenuEntry } from "@/components/shared/actions-menu";
import { LinkAliasDialog, type LinkCode } from "./link-alias-dialog";
import { TicketPrint } from "./ticket-print";
import { DirectionBadge, SituationBadge, TicketMarks } from "./ticket-badges";
import { TicketDialogs, thirdPartyLabel, type TicketDialog } from "./ticket-dialogs";
import { HISTORY_ID, HistorySection } from "./change-history";
import { RedoSection } from "./redo-section";
import { ScaleChangeBadge } from "./scale-change-parts";
import {
  DiscountsSection,
  ParticipantsSection,
  TicketFacts,
  TransportSection,
  WeightsSection,
} from "./ticket-sections";
import type { RenderTieNote } from "./ticket-note";
import { SingleDiscountNotice } from "./single-discount";
import { WeightCheckNotice } from "./weight-check";
import { TicketStatusBlock } from "./ticket-status-block";
import { ManualApprovalDialog, type ManualDecision } from "./manual-approval";
import { ManualTicketSection, manualCreatedLine } from "./manual-ticket-section";
import { correctionsOf, sourceOf } from "../api/scale-changes";
import { isHeldAtScale } from "../api/scale-removals";
import { DECIDE_FIRST, KEEP_FIRST, scaleBadgeLook } from "../lib/scale-removal";
import { SCALE_HEADING_ID, ScaleRemovalBlock } from "./scale-removal-block";
import {
  ScaleRemovalDecisionDialog,
  ScaleRemovalReasonDialog,
  type DecisionMode,
} from "./scale-removal-dialogs";
import { ScaleRemovalMarks } from "./scale-removal-parts";
import { TextLink } from "@/components/shared/text-link";

const TRAIL = [{ label: "Tickets", href: TICKETS_PATH }] as const;
const REGISTER_PURCHASE = "Registrar compra";
const OUT_OF_STOCK = "Disponível quando o ticket estiver no estoque.";
const READING_NOTE = "Carregando a nota deste ticket…";
const NOTE_HAS_PURCHASE = "A nota deste ticket já tem uma compra.";

export function ticketTitle(ticket: Pick<Ticket, "scale_code">): string {
  return `Ticket ${ticket.scale_code}`;
}

function usePurchaseEntry(ticket: Ticket, purchaseOfNote?: PurchaseOfNote): MenuEntry | null {
  const canRegister = useCan("purchase:create");
  const canReadNotes = useCan("invoice:read");
  const offered =
    canRegister &&
    ticket.direction === "inbound" &&
    !ticket.third_party &&
    isGrainTicket(ticket) &&
    !participantOf(ticket, "producer")?.own_stock;
  const { note, isReading } = useTiedNote(ticket.id, offered && canReadNotes && purchaseOfNote !== undefined);
  if (!offered) return null;

  const purchase = note && purchaseOfNote?.(note);
  if (purchase?.id) return { kind: "link", label: "Ver a compra", href: purchaseHref(purchase.id) };

  const noteReason = isReading ? READING_NOTE : purchase ? NOTE_HAS_PURCHASE : null;
  const disabledReason = ticket.stock_status === "posted" ? noteReason : OUT_OF_STOCK;
  if (disabledReason) {
    return { kind: "action", label: REGISTER_PURCHASE, onSelect: () => undefined, disabledReason };
  }
  const source = note && purchase === null ? `nota=${note.id}` : `ticket=${ticket.id}`;
  return { kind: "link", label: REGISTER_PURCHASE, href: `/comercial/compras/nova?${source}` };
}

function useMoreActions(
  ticket: Ticket,
  open: (dialog: TicketDialog) => void,
  purchaseOfNote?: PurchaseOfNote,
): MenuEntry[] {
  const canUpdate = useCan("ticket:update");
  const canDelete = useCan("ticket:delete");
  const purchase = usePurchaseEntry(ticket, purchaseOfNote);
  const canRegisterFreight = useCan("freight:create");
  const canSeeFreights = useCan("freight:read");
  const canSeeHistory = useCan("change_record:read");
  const inStock = isInStock(ticket.stock_status) ? UNDO_FIRST : null;
  const held = isHeldAtScale(ticket) ? KEEP_FIRST : null;
  return [
    ...(canUpdate && !isManualTicket(ticket) && !ticket.do_not_post
      ? [
          {
            kind: "action" as const,
            label: thirdPartyLabel(ticket),
            onSelect: () => open("third-party"),
            disabledReason: held ?? inStock,
          },
        ]
      : []),
    ...(purchase ? [purchase] : []),
    ...(canRegisterFreight
      ? [{ kind: "link" as const, label: "Registrar frete", href: `/financeiro/fretes/novo?ticket=${ticket.id}` }]
      : []),
    ...(canSeeFreights
      ? [{ kind: "link" as const, label: "Ver fretes do ticket", href: `/financeiro/fretes?ticket=${ticket.id}` }]
      : []),
    ...(canSeeHistory ? [{ kind: "link" as const, label: "Ver histórico", href: auditHref("ticket", ticket.id) }] : []),
    ...(canDelete
      ? [
          {
            kind: "destructive" as const,
            label: "Remover",
            onSelect: () => open("remove"),
            disabledReason: inStock,
          },
        ]
      : []),
  ];
}

function TicketSkeleton() {
  return (
    <div role="status" aria-busy="true" className="flex flex-col gap-6">
      <span className="sr-only">Carregando…</span>
      <Skeleton className="h-36" />
      {Array.from({ length: 2 }, (_, index) => (
        <div key={index} className="flex flex-col gap-2">
          <Skeleton className="h-6 w-40" />
          <Skeleton className="h-24" />
        </div>
      ))}
      <Skeleton className="h-40" />
    </div>
  );
}

function CorrectedLine({ ticket }: { ticket: Ticket }) {
  const last = correctionsOf(ticket)
    .filter((correction) => sourceOf(correction) !== "scale_transport")
    .at(-1);
  if (!ticket.corrected || !last) return null;
  return (
    <>
      {last.user_id === null
        ? `Corrigido pela balança em ${formatDateTime(last.corrected_at)}. `
        : `Corrigido em ${formatDateTime(last.corrected_at)} por ${last.user_name ?? EX_MEMBER}. `}
      <TextLink href={`#${HISTORY_ID}`}>Ver correções</TextLink>
    </>
  );
}

function TicketView({ ticket, timedOut, refreshing, onRefresh, onGone, extra, renderTieNote, purchaseOfNote }: {
  extra?: ReactNode;
  renderTieNote?: RenderTieNote;
  purchaseOfNote?: PurchaseOfNote;
  ticket: Ticket;
  timedOut: boolean;
  refreshing: boolean;
  onRefresh: () => void;
  onGone: () => void;
}) {
  const router = useRouter();
  const canCorrect = useCan("ticket:update");
  const statusHeading = useRef<HTMLHeadingElement>(null);
  const opener = useRef<Element | null>(null);
  const [dialog, setDialog] = useState<TicketDialog | null>(null);
  const [linking, setLinking] = useState<LinkCode | null>(null);
  const [linkOpen, setLinkOpen] = useState(false);
  const [urgent, setUrgent] = useState(false);
  const [decision, setDecision] = useState<DecisionMode | null>(null);
  const [lastDecision, setLastDecision] = useState<DecisionMode>("keep");
  const [reasonOpen, setReasonOpen] = useState(false);
  const [approval, setApproval] = useState<ManualDecision | null>(null);
  const [undoingToMark, setUndoingToMark] = useState<"asked" | "answering" | null>(null);
  const title = ticketTitle(ticket);
  const held = isHeldAtScale(ticket);
  const isManual = isManualTicket(ticket);
  const manual = manualOf(ticket);
  const description = isManual ? (
    <>
      {manual ? <span className="block">{manualCreatedLine(ticket, manual)}</span> : null}
      {ticket.corrected ? (
        <span className="block">
          <CorrectedLine ticket={ticket} />
        </span>
      ) : null}
    </>
  ) : ticket.corrected ? (
    <CorrectedLine ticket={ticket} />
  ) : undefined;

  if (undoingToMark !== null) {
    if (ticket.stock_status === "reverted") {
      setUndoingToMark(null);
      if (dialog === null && !linkOpen && decision === null && !reasonOpen) setDialog("do-not-post");
    } else if (timedOut) {
      setUndoingToMark(null);
    } else if (ticket.stock_status === "reversal_requested") {
      if (undoingToMark === "asked") setUndoingToMark("answering");
    } else if (undoingToMark === "answering") {
      setUndoingToMark(null);
    }
  }

  const remember = () => {
    opener.current = document.activeElement;
  };
  const open = (next: TicketDialog) => {
    remember();
    setUndoingToMark(null);
    setDialog(next);
  };
  const link = (code: LinkCode) => {
    remember();
    setLinking(code);
    setLinkOpen(true);
  };
  const returnFocus = (event: Event) => {
    if (opener.current?.isConnected) return;
    event.preventDefault();
    statusHeading.current?.focus();
  };
  const returnToScale = (event: Event) => {
    if (opener.current?.isConnected) return;
    event.preventDefault();
    document.getElementById(SCALE_HEADING_ID)?.focus();
  };
  const decide = (mode: DecisionMode) => {
    remember();
    setLastDecision(mode);
    setDecision(mode);
  };
  const openReason = () => {
    remember();
    setReasonOpen(true);
  };
  const entries = useMoreActions(ticket, open, purchaseOfNote);

  return (
    <>
    <TicketPrint ticket={ticket} />
    <div className="mx-auto flex w-full max-w-3xl flex-col gap-8 print:hidden">
      <DocumentTitle title={title} />
      <PageHeader
        title={title}
        className="pb-0"
        breadcrumb={<PageBreadcrumb trail={TRAIL} current={title} />}
        badges={
          <>
            <DirectionBadge direction={ticket.direction} />
            <SituationBadge ticket={ticket} />
            <TicketMarks ticket={ticket} manual={isManual} />
            <ScaleRemovalMarks removal={ticket.scale_removal} />
            <ScaleChangeBadge ticket={ticket} />
          </>
        }
        description={description}
        actions={
          <div className="flex w-full items-center gap-2 sm:w-auto">
            {canCorrect && held ? (
              <span className="flex flex-col items-start max-sm:flex-1">
                <Button type="button" variant="outline" disabled aria-describedby="corrigir-bloqueado" className="max-sm:w-full">
                  Corrigir
                </Button>
                <span id="corrigir-bloqueado" className="text-xs text-muted-foreground">
                  {KEEP_FIRST}
                </span>
              </span>
            ) : canCorrect ? (
              <Button asChild variant="outline" className="max-sm:flex-1">
                <Link href={correctionHref(ticket.id)}>Corrigir</Link>
              </Button>
            ) : null}
            <Button type="button" variant="outline" onClick={() => window.print()}>
              <Printer aria-hidden="true" data-icon="inline-start" />
              Imprimir
            </Button>
            <ActionsMenu label="Mais ações" entries={entries} className="max-sm:size-11" />
          </div>
        }
      />
      <ScaleRemovalBlock ticket={ticket} onDecide={decide} onReason={openReason} />
      <RedoSection ticket={ticket} onRefresh={onRefresh} />
      <TicketStatusBlock
        ticket={ticket}
        held={held}
        heldNote={<p className="text-muted-foreground">{DECIDE_FIRST}</p>}
        timedOut={timedOut}
        refreshing={refreshing}
        urgent={urgent}
        extra={extra}
        headingRef={statusHeading}
        actions={{
          onLink: link,
          onRepost: () => open("repost"),
          onRevert: () => open("revert"),
          onDoNotPost: () => open(ticket.stock_status === "posted" ? "undo-to-mark" : "do-not-post"),
          onUndoMark: () => open("undo-mark"),
          onDecide: (next) => {
            remember();
            setApproval(next);
          },
          onRefresh,
        }}
      />
      {isManual && manual ? <ManualTicketSection ticket={ticket} manual={manual} /> : null}
      <TicketFacts ticket={ticket} renderTieNote={renderTieNote} />
      <TransportSection ticket={ticket} onLink={link} />
      <WeightCheckNotice ticket={ticket} onRefresh={onRefresh} />
      <WeightsSection ticket={ticket} />
      <SingleDiscountNotice ticket={ticket} onRefresh={onRefresh} />
      <DiscountsSection ticket={ticket} />
      <ParticipantsSection ticket={ticket} onLink={link} />
      <HistorySection key={ticket.id} ticket={ticket} />
      <TicketDialogs
        ticket={ticket}
        dialog={dialog}
        onClose={() => setDialog(null)}
        onRefresh={onRefresh}
        onRemoved={() => router.push(TICKETS_PATH)}
        onGone={onGone}
        onChanged={() => setUrgent(true)}
        onUndoneToMark={() => setUndoingToMark("asked")}
        onCloseAutoFocus={returnFocus}
      />
      {manual?.approval ? (
        <ManualApprovalDialog
          ticket={ticket}
          version={manual.approval.version}
          decision={approval}
          onClose={() => setApproval(null)}
          onDecided={() => {
            setUrgent(true);
            onRefresh();
          }}
          onRefresh={onRefresh}
          onCloseAutoFocus={returnFocus}
        />
      ) : null}
      {ticket.scale_removal ? (
        <>
          <ScaleRemovalDecisionDialog
            ticket={ticket}
            mode={decision ?? lastDecision}
            open={decision !== null}
            onOpenChange={(next) => {
              if (!next) setDecision(null);
            }}
            onDone={() => {
              setUrgent(true);
              onRefresh();
            }}
            onRefresh={onRefresh}
            onCloseAutoFocus={returnToScale}
          />
          <ScaleRemovalReasonDialog
            ticket={ticket}
            open={reasonOpen}
            onOpenChange={setReasonOpen}
            onRefresh={onRefresh}
            onCloseAutoFocus={returnToScale}
          />
        </>
      ) : null}
      {linking ? (
        <LinkAliasDialog
          code={linking}
          open={linkOpen}
          onOpenChange={setLinkOpen}
          onLinked={() => setUrgent(true)}
          onCloseAutoFocus={returnFocus}
        />
      ) : null}
    </div>
    </>
  );
}

type TicketPageProps = {
  id: string;
  renderExtra?: (ticket: Ticket) => ReactNode;
  renderTieNote?: RenderTieNote;
  purchaseOfNote?: PurchaseOfNote;
};

function TicketDetail({ id, renderExtra, renderTieNote, purchaseOfNote }: TicketPageProps) {
  const { ticket, timedOut, restart } = useWaitedTicket(id);
  const ticketError = usePageError(ticket);
  const [seen, setSeen] = useState<Situation | null>(null);
  const [seenScale, setSeenScale] = useState<string | null | undefined>(undefined);
  const [announcement, setAnnouncement] = useState("");
  const data = ticket.data;

  const scaleLabel = data ? (scaleBadgeLook(data.scale_removal)?.label ?? null) : undefined;
  const situation = data ? situationOf(data) : null;
  if (data && situation !== null && (situation !== seen || scaleLabel !== seenScale)) {
    const parts: string[] = [];
    if (situation !== seen && seen !== null) parts.push(settledText(situation));
    if (scaleLabel !== seenScale && seenScale !== undefined && scaleLabel) {
      parts.push(`Situação na balança: ${scaleLabel}.`);
    }
    if (parts.length > 0) setAnnouncement(parts.join(" "));
    setSeen(situation);
    setSeenScale(scaleLabel);
  }

  if (ticket.isPending) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Ticket" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Ticket" />} />
        <TicketSkeleton />
      </div>
    );
  }
  if (isForbidden(ticketError)) return <ForbiddenState />;
  if (isNotFound(ticketError)) {
    return (
      <NotFoundState listName="tickets" listHref={TICKETS_PATH}>
        <TextLink href={`${TICKETS_PATH}?removidos=true&periodo=todos`}>Ver tickets removidos</TextLink>
      </NotFoundState>
    );
  }
  if (!data) {
    return (
      <div className="mx-auto w-full max-w-3xl">
        <PageHeader title="Ticket" breadcrumb={<PageBreadcrumb trail={TRAIL} current="Ticket" />} />
        <ErrorAlert message={errorMessage(ticket.error)} onRetry={() => void ticket.refetch()} />
      </div>
    );
  }

  const refresh = () => {
    restart();
    void ticket.refetch();
  };

  return (
    <>
      <p role="status" className="sr-only">
        {announcement}
      </p>
      <TicketView
        ticket={data}
        timedOut={timedOut}
        refreshing={ticket.isFetching}
        onRefresh={refresh}
        onGone={refresh}
        extra={renderExtra?.(data)}
        renderTieNote={renderTieNote}
        purchaseOfNote={purchaseOfNote}
      />
    </>
  );
}

export function TicketPage(props: TicketPageProps) {
  const canRead = useCan("ticket:read");
  return canRead ? <TicketDetail {...props} /> : <ForbiddenState />;
}
