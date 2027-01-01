"use client";

import { TriangleAlert } from "lucide-react";
import Link from "next/link";
import { createContext, useContext, type ReactNode, type RefObject } from "react";

import { Quantity } from "@/components/shared/formatted-values";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan, useCanAny } from "@/lib/account/active-company-context";
import { formatDateTime } from "@/lib/formatters";
import { REGISTER_MOVEMENT } from "@/lib/permissions";
import { cn } from "@/lib/utils";

import { usePostedHarvests, type ExitPart, type PostedHarvest } from "../api/posted-harvests";
import { useRefusedBill } from "../api/refused-bill";
import { useTicketNote } from "../api/ticket-note";
import { repostWarning, waitsForMonth } from "../lib/closed-month";
import { isManualTicket, manualOf } from "../lib/manual-ticket";
import type { Ticket } from "../api/tickets";
import { canBeCovered, duplicateLines, exitKindAndQuantity, exitWhenAndWho } from "../lib/do-not-post";
import { SEE_UNDO_LABEL, undoEntryHref } from "../lib/entry-reversal";
import {
  EX_MEMBER,
  SITUATION_LABELS,
  correctionHref,
  situationOf,
  ticketHref,
  type Situation,
} from "../lib/labels";
import { harvestLabel } from "../lib/refused-loads";
import {
  SENT_BEFORE_RULE,
  discountsTotal,
  isGrainTicket,
  linksComplete,
  missingLinks,
  participantOf,
  rejectionCause,
  reversalRejection,
  sentBeforeRule,
  stockWeightOf,
} from "../lib/ticket-view";
import { useCanUntieNote } from "../lib/use-can-untie-note";
import { HeldChangeNotice, WaitingForMonth } from "./closed-month-notice";
import { DO_NOT_POST_LABEL } from "./do-not-post-dialog";
import { useExitHref } from "./do-not-post-parts";
import type { LinkCode } from "./link-alias-dialog";
import { ManualApprovalContent, RELAUNCH_TO_APPROVE, type ManualDecision } from "./manual-approval";
import { NegativeBalanceNotice } from "./negative-balance-notice";
import { POST_ANYWAY_LABEL } from "./repost-ticket-dialog";
import { kilos, movementWord } from "./stock-dialogs";
import { SITUATION_LOOK } from "./ticket-badges";
import { UNDO_MARK_LABEL, seeExitLabel } from "./undo-do-not-post-dialog";
import { TextLink } from "@/components/shared/text-link";

export const STATUS_HEADING_ID = "situacao-no-estoque";
export const STOCK_WHO = "O estoque";
export const ASK_FOR_LINKS = "Peça a quem cuida dos códigos da balança para vincular.";

const ALERT_VARIANT: Readonly<Record<Situation, "default" | "success" | "warning" | "destructive" | "info">> = {
  skipped: "default",
  awaiting_links: "warning",
  requested: "info",
  posted: "success",
  rejected: "destructive",
  reversal_requested: "info",
  reverted: "default",
  conferir_duplicado: "warning",
  nao_lancado: "default",
  esperando_aprovacao: "warning",
  aprovacao_recusada: "destructive",
};

export function productCode(ticket: Ticket): LinkCode | null {
  if (!ticket.product) return null;
  return {
    kind: "product",
    id: ticket.product.alias_id,
    name: ticket.product.name,
    external_id: ticket.product.external_id,
    scale_name: ticket.scale_name,
    product_id: ticket.product.product_id,
    product_name: ticket.product.product_name,
    no_stock: false,
  };
}

export function participantCode(ticket: Ticket, participant: Ticket["participants"][number]): LinkCode {
  return {
    kind: "participant",
    id: participant.alias_id,
    name: participant.name,
    external_id: participant.external_id,
    partner_type: participant.partner_type,
    scale_name: ticket.scale_name,
    partner_id: participant.partner_id,
    partner_name: participant.partner_name,
    own_stock: participant.own_stock,
  };
}

const HeldContext = createContext(false);

function useCanTouchStock(): boolean {
  const canUpdate = useCan("ticket:update");
  const held = useContext(HeldContext);
  return canUpdate && !held;
}

export type StatusActions = {
  onLink: (code: LinkCode) => void;
  onRepost: () => void;
  onRevert: () => void;
  onDoNotPost: () => void;
  onUndoMark: () => void;
  onDecide: (decision: ManualDecision) => void;
  onRefresh: () => void;
};

function Buttons({ children }: { children: ReactNode }) {
  return <div className="mt-3 flex flex-col gap-2 sm:flex-row sm:flex-wrap">{children}</div>;
}

const BUTTON = "max-sm:w-full";
const OUTLINE = cn(BUTTON, "text-foreground");

function DoNotPostButton({
  ticket,
  actions,
  primary = false,
}: {
  ticket: Ticket;
  actions: StatusActions;
  primary?: boolean;
}) {
  const canTouch = useCanTouchStock();
  if (!canTouch || !canBeCovered(ticket)) return null;
  return (
    <Button
      type="button"
      variant={primary ? "default" : "outline"}
      className={primary ? BUTTON : OUTLINE}
      onClick={actions.onDoNotPost}
    >
      {DO_NOT_POST_LABEL}
    </Button>
  );
}

function namedOrCode(name: string | null, code: string | null): string {
  return name === null ? `código ${code ?? ""}`.trim() : name;
}

export const MANUAL_SKIPPED_TEXT =
  "O peso final é 0 kg, então não há o que lançar. Se os pesos estão errados, corrija o ticket.";

function SkippedText({ ticket }: { ticket: Ticket }) {
  if (isManualTicket(ticket)) return <p>{MANUAL_SKIPPED_TEXT}</p>;
  if (ticket.third_party) {
    return <p>É uma pesagem avulsa: o caminhão é de terceiros. Não mexe no estoque e não gera cobrança.</p>;
  }
  if (ticket.product === null) {
    return <p>O ticket não tem produto, então não há o que lançar. Se o produto foi esquecido, corrija o ticket.</p>;
  }
  if (ticket.net_weight_kg === 0) {
    return <p>O peso líquido é 0 kg, então não há o que lançar. Se o peso está errado, corrija o ticket.</p>;
  }
  return null;
}

function AwaitingContent({ ticket, actions }: { ticket: Ticket; actions: StatusActions }) {
  const canLinkProduct = useCan("product_alias:update");
  const canLinkParticipant = useCan("participant_alias:update");
  const canCorrect = useCan("ticket:update");
  const canMark = useCanTouchStock() && canBeCovered(ticket);
  const missing = missingLinks(ticket);
  const producer = participantOf(ticket, "producer");
  const product = ticket.product;
  const items: ReactNode[] = [];
  const buttons: { key: string; node: (primary: boolean) => ReactNode }[] = [];
  let needsSomeone = false;

  if (missing.product && product) {
    items.push(
      <li key="product">
        {product.name === null
          ? `Vincular o produto do código ${product.external_id ?? ""}`
          : `Vincular o produto “${product.name}” (código ${product.external_id ?? ""})`}
      </li>,
    );
    const code = productCode(ticket);
    if (canLinkProduct && code) {
      buttons.push({
        key: "product",
        node: (primary) => (
          <Button
            type="button"
            variant={primary ? "default" : "outline"}
            className={primary ? BUTTON : OUTLINE}
            aria-label={`Vincular produto ${namedOrCode(product.name, product.external_id)}`}
            onClick={() => actions.onLink(code)}
          >
            Vincular produto
          </Button>
        ),
      });
    } else {
      needsSomeone = true;
    }
  }
  if (missing.producer === "unlinked" && producer) {
    items.push(
      <li key="producer">
        {producer.name === null
          ? `Vincular o produtor do código ${producer.external_id ?? ""}`
          : `Vincular o produtor “${producer.name}” (código ${producer.external_id ?? ""})`}
      </li>,
    );
    if (canLinkParticipant) {
      buttons.push({
        key: "producer",
        node: (primary) => (
          <Button
            type="button"
            variant={primary ? "default" : "outline"}
            className={primary ? BUTTON : OUTLINE}
            aria-label={`Vincular produtor ${namedOrCode(producer.name, producer.external_id)}`}
            onClick={() => actions.onLink(participantCode(ticket, producer))}
          >
            Vincular produtor
          </Button>
        ),
      });
    } else {
      needsSomeone = true;
    }
  }
  if (missing.producer === "none") {
    items.push(
      <li key="no-producer">
        O ticket não tem produtor. Corrija o ticket e escolha o produtor, ou remova o ticket.
      </li>,
    );
    if (canCorrect) {
      buttons.push({
        key: "correct",
        node: (primary) => (
          <Button asChild variant={primary ? "default" : "outline"} className={primary ? BUTTON : OUTLINE}>
            <Link href={correctionHref(ticket.id)}>Corrigir ticket</Link>
          </Button>
        ),
      });
    }
  }

  if (canMark) {
    buttons.push({ key: "do-not-post", node: () => <DoNotPostButton ticket={ticket} actions={actions} /> });
  }

  return (
    <>
      <p>
        O ticket entra no estoque quando o produto e o produtor estiverem vinculados ao cadastro do sistema.
      </p>
      {items.length > 0 ? (
        <div>
          <p>Falta:</p>
          <ul className="ml-5 list-disc">{items}</ul>
        </div>
      ) : null}
      {needsSomeone ? <p>{ASK_FOR_LINKS}</p> : null}
      <p>Depois do vínculo, o ticket entra no estoque em cerca de 1 minuto.</p>
      <p>Enquanto isso, o ticket aparece no sininho do sistema, para quem pode ver os tickets.</p>
      {buttons.length > 0 ? (
        <Buttons>
          {buttons.map((button, index) => (
            <span key={button.key} className="contents">
              {button.node(index === 0)}
            </span>
          ))}
        </Buttons>
      ) : null}
    </>
  );
}

function harvestText(ticket: Ticket, used: PostedHarvest | undefined): string {
  const chosen = ticket.harvest_id !== null || ticket.without_harvest;
  const harvest = chosen ? ticket : used;
  if (!harvest) return "Safra: escolhida pelo estoque";
  const name = harvest.harvest_id === null ? "sem safra" : (harvest.harvest_name ?? "não encontrada");
  return `Safra: ${name} (${chosen ? "escolhida" : "escolhida pelo estoque"})`;
}

function ExitParts({ parts }: { parts: ExitPart[] }) {
  return (
    <div>
      <p>O estoque dividiu a saída assim:</p>
      <ul className="flex flex-col gap-1">
        {parts.map((part) => (
          <li key={part.movement_id} className="flex flex-wrap items-center gap-x-2">
            <span>
              {`${harvestLabel(part)}: `}
              <Quantity value={part.quantity} unit="kg" also="sc" layout="inline" />
            </span>
            <TextLink href={`/estoque/movimentos/${part.movement_id}`} className="max-md:py-2">
              Ver o movimento
              <span className="sr-only">{`: ${harvestLabel(part)}`}</span>
            </TextLink>
          </li>
        ))}
      </ul>
    </div>
  );
}

function PostedContent({ ticket, actions }: { ticket: Ticket; actions: StatusActions }) {
  const canRevert = useCanTouchStock();
  const canSeeMovements = useCan("movement:read");
  const canRegister = useCanAny(REGISTER_MOVEMENT);
  const { harvest, parts } = usePostedHarvests(ticket);
  const producer = participantOf(ticket, "producer");
  const product = ticket.product;
  const productText = product
    ? (product.product_name ?? product.name ?? `código ${product.external_id ?? ""}`)
    : "";
  const ownerText = producer
    ? producer.own_stock
      ? "o estoque da companhia"
      : (producer.partner_name ?? producer.name ?? `código ${producer.external_id ?? ""}`)
    : "";
  const inbound = ticket.direction === "inbound";
  const ofOwner = !inbound && producer?.own_stock ? "do estoque da companhia" : `${inbound ? "para" : "de"} ${ownerText}`;
  const refusal = ticket.stock_rejection
    ? reversalRejection(ticket.stock_rejection, ticket.closed_month, canRegister)
    : null;
  const canSeeUndo =
    canRevert && ticket.direction === "inbound" && ticket.stock_rejection === "insufficient_stock";
  return (
    <>
      <p>
        {`O estoque registrou ${movementWord(ticket)} de ${kilos(stockWeightOf(ticket))} de ${productText} ${ofOwner}.`}
      </p>
      {sentBeforeRule(ticket) ? (
        <>
          <p>{`Peso lançado: ${kilos(ticket.net_weight_kg)}`}</p>
          <p>{SENT_BEFORE_RULE}</p>
          {discountsTotal(ticket) > 0 ? (
            <p>{`Para o estoque usar o peso final (${kilos(ticket.final_weight_kg)}), desfaça o lançamento e relance o ticket.`}</p>
          ) : null}
        </>
      ) : (
        <p>{`Peso lançado: ${kilos(stockWeightOf(ticket))} (peso final)`}</p>
      )}
      <ResidueText ticket={ticket} productText={productText} />
      {parts.length > 0 ? (
        <ExitParts parts={parts} />
      ) : ticket.posted_harvest_id || isGrainTicket(ticket) ? (
        <p>{harvestText(ticket, harvest)}</p>
      ) : null}
      <HeldChangeNotice ticket={ticket} />
      {canSeeMovements ? (
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span>Movimento:</span>
          {ticket.stock_movement_id && parts.length === 0 ? (
            <>
              <TextLink href={`/estoque/movimentos/${ticket.stock_movement_id}`} className="max-md:py-2">
                Ver o movimento
              </TextLink>
              <span aria-hidden="true">·</span>
            </>
          ) : null}
          <TextLink
            href={`/estoque/movimentos?origem=ticket&origem_id=${ticket.id}`}
            className="max-md:py-2"
          >
            Ver todos os movimentos deste ticket
          </TextLink>
        </div>
      ) : null}
      {ticket.stock_negative_balance ? (
        <NegativeBalanceNotice
          ticket={ticket}
          negative={ticket.stock_negative_balance}
          ownerText={ownerText}
          productText={productText}
        />
      ) : null}
      {refusal ? (
        <Alert variant="destructive" role="status" className="mt-2">
          <AlertDescription>
            <p>Não foi possível desfazer o lançamento.</p>
            <p>{refusal.text}</p>
            <RefusedBill id={ticket.stock_rejection_title_id} />
            {refusal.code ? <p className="text-muted-foreground">{`Código: ${refusal.code}`}</p> : null}
            {canSeeUndo ? (
              <Button
                asChild
                variant="outline"
                className={cn(OUTLINE, "mt-2 max-md:h-auto max-md:min-h-12 max-md:whitespace-normal")}
              >
                <Link href={undoEntryHref(ticket.id)}>{SEE_UNDO_LABEL}</Link>
              </Button>
            ) : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {canRevert ? (
        <Buttons>
          <Button type="button" variant="outline" className={OUTLINE} onClick={actions.onRevert}>
            Desfazer lançamento
          </Button>
          <DoNotPostButton ticket={ticket} actions={actions} />
        </Buttons>
      ) : null}
    </>
  );
}

const RESIDUE_SETTINGS = "na página “Resíduo da limpeza”, em Estoque.";

function ResidueText({ ticket, productText }: { ticket: Ticket; productText: string }) {
  const canOpenSettings = useCan("product:read");
  const canSeeMovements = useCan("movement:read");
  if (ticket.residue) {
    const { weight_kg, product_name, movement_id } = ticket.residue;
    return (
      <p>
        {`Resíduo gerado: ${kilos(weight_kg)} de ${product_name ?? "um produto removido"}`}
        {canSeeMovements ? (
          <>
            {". "}
            <TextLink href={`/estoque/movimentos/${movement_id}`} className="max-md:py-2">
              Ver o movimento do resíduo
            </TextLink>
          </>
        ) : null}
      </p>
    );
  }
  if (!ticket.residue_skipped) return null;
  return (
    <p>
      {ticket.residue_skipped === "no_residue_product"
        ? `Resíduo não lançado: defina o produto do resíduo de ${productText} ${RESIDUE_SETTINGS}`
        : `Resíduo não lançado: o produto do resíduo de ${productText} foi removido ou não é medido em quilos. Escolha outro ${RESIDUE_SETTINGS}`}
      {canOpenSettings ? (
        <>
          {" "}
          <TextLink href="/estoque/residuo-da-limpeza" className="max-md:py-2">
            Abrir Resíduo da limpeza
          </TextLink>
        </>
      ) : null}
    </p>
  );
}

function RefusedBill({ id }: { id: string | null }) {
  const canReadBills = useCan("title:read");
  const bill = useRefusedBill(id, { enabled: canReadBills });
  if (!canReadBills || !bill.data) return null;
  const path = bill.data.kind === "payable" ? "contas-a-pagar" : "contas-a-receber";
  return (
    <p>
      {"Conta: "}
      <TextLink href={`/financeiro/${path}/${bill.data.id}`} className="max-md:py-2">
        {bill.data.description}
      </TextLink>
    </p>
  );
}

function RejectedContent({ ticket, actions }: { ticket: Ticket; actions: StatusActions }) {
  const canRepost = useCanTouchStock();
  const canLinkProduct = useCan("product_alias:update");
  const canLinkParticipant = useCan("participant_alias:update");
  const canUntieNote = useCanUntieNote();
  const cause = rejectionCause(ticket.stock_rejection ?? "", ticket, canUntieNote);
  const producer = participantOf(ticket, "producer");
  const product = productCode(ticket);
  const notes = useTicketNote(ticket.id, false).data;
  const note = notes?.meta.total === 1 ? notes.data[0] : undefined;
  if (waitsForMonth(ticket) && ticket.closed_month) return <WaitingForMonth ticket={ticket} />;
  let fix: ReactNode = null;
  let fixIsLink = false;
  if (cause.fix === "product" && product && canLinkProduct) {
    fixIsLink = true;
    fix = (
      <Button type="button" className={BUTTON} onClick={() => actions.onLink(product)}>
        Trocar o produto vinculado
      </Button>
    );
  } else if (cause.fix === "producer" && producer && canLinkParticipant) {
    fixIsLink = true;
    fix = (
      <Button type="button" className={BUTTON} onClick={() => actions.onLink(participantCode(ticket, producer))}>
        Trocar o produtor vinculado
      </Button>
    );
  } else if (cause.fix === "manual" && canRepost) {
    fixIsLink = true;
    fix = (
      <Button asChild className={BUTTON}>
        <Link href={correctionHref(ticket.id)}>Corrigir ticket</Link>
      </Button>
    );
  } else if (cause.fix === "correct" && canRepost) {
    fix = (
      <Button asChild variant="outline" className={OUTLINE}>
        <Link href={correctionHref(ticket.id)}>Corrigir ticket</Link>
      </Button>
    );
  } else if (cause.fix === "note" && note && canUntieNote) {
    fixIsLink = true;
    fix = (
      <Button asChild className={BUTTON}>
        <Link href={`/fiscal/notas/${note.id}`}>{`Abrir a nota ${note.number}`}</Link>
      </Button>
    );
  }
  const repostIsSecond = fixIsLink || (cause.fix === "note" && notes?.meta.total !== 0);
  const repost = canRepost ? (
    <Button
      type="button"
      variant={repostIsSecond ? "outline" : "default"}
      className={repostIsSecond ? OUTLINE : BUTTON}
      onClick={actions.onRepost}
    >
      Relançar no estoque
    </Button>
  ) : null;
  return (
    <>
      <p>O estoque não registrou este ticket.</p>
      {ticket.old_ticket_in_review ? <WaitingForMonth ticket={ticket} /> : <p>{cause.text}</p>}
      {cause.code ? <p className="text-muted-foreground">{`Código: ${cause.code}`}</p> : null}
      {fix || repost ? (
        <Buttons>
          {fixIsLink ? fix : repost}
          {fixIsLink ? repost : fix}
          <DoNotPostButton ticket={ticket} actions={actions} />
        </Buttons>
      ) : null}
    </>
  );
}

function DuplicateSentences({ ticket }: { ticket: Ticket }) {
  return duplicateLines(ticket).map((line) => (
    <div key={line.ticketId} className="flex flex-col items-start gap-1">
      <p>{line.text}</p>
      <TextLink href={ticketHref(line.ticketId)} className="max-md:py-2">
        {`Ver ticket ${line.code}`}
      </TextLink>
    </div>
  ));
}

function DuplicateContent({ ticket, actions }: { ticket: Ticket; actions: StatusActions }) {
  const canTouch = useCanTouchStock();
  const known = duplicateLines(ticket).length > 0;
  return (
    <>
      {known ? <DuplicateSentences ticket={ticket} /> : <p>{rejectionCause(ticket.stock_rejection ?? "").text}</p>}
      {canTouch ? (
        <Buttons>
          <DoNotPostButton ticket={ticket} actions={actions} primary />
          <Button type="button" variant="outline" className={OUTLINE} onClick={actions.onRepost}>
            {POST_ANYWAY_LABEL}
          </Button>
        </Buttons>
      ) : null}
    </>
  );
}

function DoNotPostContent({
  mark,
  actions,
}: {
  mark: NonNullable<Ticket["do_not_post"]>;
  actions: StatusActions;
}) {
  const canUndo = useCan("ticket:update");
  const href = useExitHref()(mark);
  return (
    <>
      <p>Carga já lançada à mão.</p>
      <LabeledValueList className="text-foreground">
        {mark.exit ? (
          <LabeledValue
            label="Saída"
            value={`${exitWhenAndWho(mark.exit)} · ${exitKindAndQuantity(mark.covered_by, mark.exit)}`}
          />
        ) : null}
        <LabeledValue label="Marcado por" value={`${mark.user_name ?? EX_MEMBER}, ${formatDateTime(mark.marked_at)}`} />
        <LabeledValue label="Motivo" value={mark.reason} />
        {mark.difference_kg !== null ? (
          <LabeledValue label="Diferença" value={`${kilos(mark.difference_kg)} a mais que o digitado`} />
        ) : null}
        {mark.exit_free_kg !== null ? (
          <LabeledValue label="Ainda sobra na saída" value={kilos(mark.exit_free_kg)} />
        ) : null}
      </LabeledValueList>
      {href ? (
        <TextLink href={href} className="self-start max-md:py-2">
          {seeExitLabel(mark.covered_by)}
        </TextLink>
      ) : null}
      {canUndo ? (
        <Buttons>
          <Button type="button" variant="outline" className={OUTLINE} onClick={actions.onUndoMark}>
            {UNDO_MARK_LABEL}
          </Button>
        </Buttons>
      ) : null}
    </>
  );
}

function DuplicateWarning({ ticket }: { ticket: Ticket }) {
  if (situationOf(ticket) === "conferir_duplicado" || duplicateLines(ticket).length === 0) return null;
  return (
    <Alert variant="warning" role={undefined} className="mt-2">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col gap-2">
        <DuplicateSentences ticket={ticket} />
      </AlertDescription>
    </Alert>
  );
}

export function TicketStatusBlock({
  ticket,
  actions,
  timedOut,
  refreshing,
  urgent,
  headingRef,
  extra,
  held = false,
  heldNote,
}: {
  held?: boolean;
  heldNote?: ReactNode;
  ticket: Ticket;
  actions: StatusActions;
  timedOut: boolean;
  refreshing: boolean;
  urgent: boolean;
  headingRef?: RefObject<HTMLHeadingElement | null>;
  extra?: ReactNode;
}) {
  const canRepost = useCan("ticket:update") && !held;
  const status = ticket.stock_status;
  const situation = situationOf(ticket);
  const mark = ticket.do_not_post;
  const Icon = SITUATION_LOOK[situation].icon;
  const label = SITUATION_LABELS[situation];
  const refusalShown =
    (status === "rejected" && situation !== "esperando_aprovacao") || (status === "posted" && ticket.stock_rejection !== null);
  const waitingJob = status === "awaiting_links" && linksComplete(ticket);
  const stillWaiting =
    timedOut && (status === "requested" || status === "reversal_requested" || waitingJob) ? (
      <StillWaitingNotice
        who={STOCK_WHO}
        onRefresh={actions.onRefresh}
        refreshing={refreshing}
        className="mt-2 text-foreground"
      />
    ) : null;

  let content: ReactNode;
  switch (situation) {
    case "nao_lancado":
      content = mark ? <DoNotPostContent mark={mark} actions={actions} /> : null;
      break;
    case "conferir_duplicado":
      content = <DuplicateContent ticket={ticket} actions={actions} />;
      break;
    case "esperando_aprovacao":
    case "aprovacao_recusada":
      content = <ManualApprovalContent ticket={ticket} onDecide={actions.onDecide} />;
      break;
    case "skipped":
      content = <SkippedText ticket={ticket} />;
      break;
    case "awaiting_links":
      content = <AwaitingContent ticket={ticket} actions={actions} />;
      break;
    case "requested":
      content = (
        <p>{`O estoque está registrando ${movementWord(ticket)} de ${kilos(stockWeightOf(ticket))}. Costuma levar poucos segundos.`}</p>
      );
      break;
    case "posted":
      content = <PostedContent ticket={ticket} actions={actions} />;
      break;
    case "rejected":
      content = <RejectedContent ticket={ticket} actions={actions} />;
      break;
    case "reversal_requested":
      content = <p>O estoque está desfazendo o lançamento. Costuma levar poucos segundos.</p>;
      break;
    case "reverted":
      content = (
        <>
          <p>O ticket não conta mais no estoque. Corrija o que for preciso e relance o ticket.</p>
          {manualOf(ticket)?.approval?.status === "waiting" ? <p>{RELAUNCH_TO_APPROVE}</p> : null}
          {ticket.closed_month ? <p>{repostWarning(ticket.closed_month)}</p> : null}
          {canRepost ? (
            <Buttons>
              <Button type="button" className={BUTTON} onClick={actions.onRepost}>
                Relançar no estoque
              </Button>
              <DoNotPostButton ticket={ticket} actions={actions} />
            </Buttons>
          ) : null}
        </>
      );
      break;
  }

  return (
    <Alert
      variant={ALERT_VARIANT[situation]}
      role={refusalShown && urgent ? "alert" : "status"}
      className="max-sm:text-base"
    >
      <Icon aria-hidden="true" />
      <AlertTitle>
        <h2 ref={headingRef} id={STATUS_HEADING_ID} tabIndex={-1} className="text-base font-semibold">
          <span className="sr-only">Situação no estoque:</span> {label}
        </h2>
      </AlertTitle>
      <AlertDescription className="flex flex-col gap-2 max-sm:text-base [&_p:not(:last-child)]:mb-0">
        <HeldContext.Provider value={held}>{content}</HeldContext.Provider>
        <DuplicateWarning ticket={ticket} />
        {held && !mark ? heldNote : null}
        {extra}
        {stillWaiting}
      </AlertDescription>
    </Alert>
  );
}
