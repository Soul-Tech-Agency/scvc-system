"use client";

import Link from "next/link";
import { createContext, useContext, type ReactNode, type RefObject } from "react";

import { StillWaitingNotice } from "@/components/shared/still-waiting-notice";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { formatDateTime } from "@/lib/formatters";
import { cn } from "@/lib/utils";

import { isManualTicket } from "../api/manual-contract";
import type { StockStatus, Ticket } from "../api/tickets";
import { STOCK_STATUS_LABELS, correctionHref } from "../lib/labels";
import {
  SENT_BEFORE_RULE,
  discountsTotal,
  linksComplete,
  missingLinks,
  participantOf,
  rejectionCause,
  reversalRejection,
  sentBeforeRule,
  stockWeightOf,
} from "../lib/ticket-view";
import type { LinkCode } from "./link-alias-dialog";
import { kilos, movementWord } from "./stock-dialogs";
import { STATUS_LOOK } from "./ticket-badges";
import { TextLink } from "@/components/shared/text-link";

export const STATUS_HEADING_ID = "situacao-no-estoque";
export const STOCK_WHO = "O estoque";
export const ASK_FOR_LINKS = "Peça a quem cuida dos códigos da balança para vincular.";

const ALERT_VARIANT: Readonly<Record<StockStatus, "default" | "success" | "warning" | "destructive" | "info">> = {
  skipped: "default",
  awaiting_links: "warning",
  requested: "info",
  posted: "success",
  rejected: "destructive",
  reversal_requested: "info",
  reverted: "default",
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
  onRefresh: () => void;
};

function Buttons({ children }: { children: ReactNode }) {
  return <div className="mt-3 flex flex-col gap-2 sm:flex-row sm:flex-wrap">{children}</div>;
}

const BUTTON = "max-sm:h-11 max-sm:w-full";
const OUTLINE = cn(BUTTON, "text-foreground");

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
          : `Vincular o produto «${product.name}» (código ${product.external_id ?? ""})`}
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
          : `Vincular o produtor «${producer.name}» (código ${producer.external_id ?? ""})`}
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

  const responsible = ticket.scale_responsible_name;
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
      <p>
        {responsible
          ? `Tickets sem vínculo há mais de 24 horas geram um aviso por WhatsApp para o responsável da balança, ${responsible}.`
          : "Tickets sem vínculo há mais de 24 horas geram um aviso por WhatsApp para o responsável da balança."}
      </p>
      {ticket.alerted_at ? <p>{`Último aviso: ${formatDateTime(ticket.alerted_at)}.`}</p> : null}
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

function PostedContent({ ticket, actions }: { ticket: Ticket; actions: StatusActions }) {
  const canRevert = useCanTouchStock();
  const canSeeMovements = useCan("movement:read");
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
  const preposition = ticket.direction === "inbound" ? "para" : "de";
  const harvest =
    ticket.harvest_id === null
      ? "Safra: escolhida pelo estoque"
      : ticket.harvest_name === null
        ? "Safra: não encontrada (escolhida)"
        : `Safra: ${ticket.harvest_name} (escolhida)`;
  const refusal = ticket.stock_rejection ? reversalRejection(ticket.stock_rejection) : null;
  return (
    <>
      <p>
        {`O estoque registrou ${movementWord(ticket)} de ${kilos(stockWeightOf(ticket))} de ${productText} ${preposition} ${ownerText}.`}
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
      <p>{harvest}</p>
      {canSeeMovements ? (
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
          <span>Movimento:</span>
          {ticket.stock_movement_id ? (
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
      {refusal ? (
        <Alert variant="destructive" role="status" className="mt-2">
          <AlertDescription>
            <p>Não foi possível desfazer o lançamento.</p>
            <p>{refusal.text}</p>
            {refusal.code ? <p className="text-muted-foreground">{`Código: ${refusal.code}`}</p> : null}
          </AlertDescription>
        </Alert>
      ) : null}
      {canRevert ? (
        <Buttons>
          <Button type="button" variant="outline" className={OUTLINE} onClick={actions.onRevert}>
            Desfazer lançamento
          </Button>
        </Buttons>
      ) : null}
    </>
  );
}

function RejectedContent({ ticket, actions }: { ticket: Ticket; actions: StatusActions }) {
  const canRepost = useCanTouchStock();
  const canLinkProduct = useCan("product_alias:update");
  const canLinkParticipant = useCan("participant_alias:update");
  const cause = rejectionCause(ticket.stock_rejection ?? "", ticket);
  const producer = participantOf(ticket, "producer");
  const product = productCode(ticket);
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
  }
  const repost = canRepost ? (
    <Button
      type="button"
      variant={fixIsLink ? "outline" : "default"}
      className={fixIsLink ? OUTLINE : BUTTON}
      onClick={actions.onRepost}
    >
      Relançar no estoque
    </Button>
  ) : null;
  return (
    <>
      <p>O estoque não registrou este ticket.</p>
      <p>{cause.text}</p>
      {cause.code ? <p className="text-muted-foreground">{`Código: ${cause.code}`}</p> : null}
      {fix || repost ? (
        <Buttons>
          {fixIsLink ? fix : repost}
          {fixIsLink ? repost : fix}
        </Buttons>
      ) : null}
    </>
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
  const Icon = STATUS_LOOK[status].icon;
  const label = STOCK_STATUS_LABELS[status];
  const refusalShown = status === "rejected" || (status === "posted" && ticket.stock_rejection !== null);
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
  switch (status) {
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
          {canRepost ? (
            <Buttons>
              <Button type="button" className={BUTTON} onClick={actions.onRepost}>
                Relançar no estoque
              </Button>
            </Buttons>
          ) : null}
        </>
      );
      break;
  }

  return (
    <Alert
      variant={ALERT_VARIANT[status]}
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
        {held ? heldNote : null}
        {extra}
        {stillWaiting}
      </AlertDescription>
    </Alert>
  );
}
