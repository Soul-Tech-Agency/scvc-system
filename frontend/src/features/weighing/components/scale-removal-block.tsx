"use client";

import { Hourglass, Pin, RotateCcw, Trash2, TriangleAlert, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";

import { TextLink } from "@/components/shared/text-link";
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { formatDateTime } from "@/lib/formatters";

import { removalOf, type ScaleRemoval } from "../api/scale-removals";
import type { Ticket } from "../api/tickets";
import { REMOVED_IN_CLOSED_MONTH } from "../lib/closed-month";
import { EX_MEMBER } from "../lib/labels";
import {
  ACCEPT_LABEL,
  ASK_TO_DECIDE,
  BACK_AT_SCALE,
  CAME_BACK,
  CONSUMED_GUIDE,
  KEPT_LABEL,
  OUT_OF_STOCK,
  REMOVED_AT_SCALE,
  REVIEW_PATH,
  cameBack,
  canDecide,
  isOutOfStock,
  keepLabel,
  linksNotRead,
  removedAt,
  showsLinkedReason,
} from "../lib/scale-removal";
import type { DecisionMode } from "./scale-removal-dialogs";
import { LinkedRecords, LinksNotRead, RemovalReasonLine, ReviewReasons } from "./scale-removal-parts";

export const SCALE_HEADING_ID = "situacao-na-balanca";

const HEADINGS: Partial<Record<ScaleRemoval["status"], string>> = { kept: KEPT_LABEL, returned: BACK_AT_SCALE };

type Look = { variant: "info" | "warning" | "default" | "success"; icon: LucideIcon };

function lookOf(removal: ScaleRemoval): Look {
  switch (removal.status) {
    case "open":
    case "reverting":
      return { variant: "info", icon: Hourglass };
    case "in_review":
      return { variant: "warning", icon: TriangleAlert };
    case "kept":
      return { variant: "default", icon: Pin };
    case "returned":
      return removal.outcome === "returned_reposted"
        ? { variant: "success", icon: RotateCcw }
        : { variant: "info", icon: RotateCcw };
    default:
      return { variant: "default", icon: Trash2 };
  }
}

function sentence(removal: ScaleRemoval, isOut: boolean): string {
  const who = removal.removed_by_scale_user ? `, por ${removal.removed_by_scale_user}` : "";
  const at = `${removedAt(removal)}${who}`;
  const linked = (removal.links ?? []).length > 0;
  switch (removal.status) {
    case "open":
      return `Este ticket foi excluído na balança em ${at}. O sistema está conferindo o que fazer com ele.`;
    case "reverting":
      return `Este ticket foi excluído na balança em ${at}. O estoque está estornando o lançamento. Costuma levar poucos segundos.`;
    case "in_review":
      if (removal.reasons.includes("linked_after_reversal")) {
        return `Este ticket foi excluído na balança em ${at}. O estoque já foi estornado, mas um lançamento ligado apareceu depois. Revise em Balança: para revisar.`;
      }
      if (isOut) return `Este ticket foi excluído na balança em ${at}.`;
      return linked
        ? `Este ticket foi excluído na balança em ${at}, mas já tem lançamentos ligados a ele. Nada foi estornado. Revise em Balança: para revisar.`
        : `Este ticket foi excluído na balança em ${at}. Nada foi estornado.`;
    case "excluded":
      switch (removal.outcome) {
        case "reversed_by_system":
          return `Este ticket foi excluído na balança em ${at}. O sistema estornou o estoque em ${formatDateTime(removal.reversed_at)}.`;
        case "not_in_stock":
          return `Este ticket foi excluído na balança em ${at}. Ele não estava no estoque; nada foi estornado.`;
        case "already_reversed":
          return `Este ticket foi excluído na balança em ${at}. Já estava desfeito no sistema; nada foi estornado.`;
        default:
          return `Este ticket foi excluído na balança em ${at}. ${removal.resolved_by?.name ?? EX_MEMBER} estornou o estoque na revisão, em ${formatDateTime(removal.resolved_at)}.`;
      }
    case "kept":
      return `Este ticket foi excluído na balança em ${at}, mas ${removal.resolved_by?.name ?? EX_MEMBER} o manteve no sistema em ${formatDateTime(removal.resolved_at)}.`;
    case "returned":
      return removal.outcome === "returned_reposted"
        ? `Este ticket voltou na balança em ${formatDateTime(removal.returned_at)}. O sistema o relançou no estoque.`
        : `Voltou na balança em ${formatDateTime(removal.returned_at)}. Relance no estoque se estiver certo.`;
  }
}

export function ScaleRemovalBlock({
  ticket,
  onDecide,
  onReason,
  extra,
}: {
  ticket: Ticket;
  onDecide: (mode: DecisionMode) => void;
  onReason: () => void;
  extra?: ReactNode;
}) {
  const canUpdate = useCan("ticket:update");
  const removal = removalOf(ticket);
  if (!removal) return null;
  const look = lookOf(removal);
  const Icon = look.icon;
  const decide = canDecide(removal.status);
  const code = ticket.scale_code;
  const working = removal.status === "open" || removal.status === "reverting";
  const reviewing = removal.status === "in_review";
  const decisions = decide.revert || decide.keep;
  const isOut = reviewing && isOutOfStock(ticket, removal);

  return (
    <Alert variant={look.variant} role={working ? "status" : undefined} className="max-sm:text-base">
      <Icon aria-hidden="true" />
      <AlertTitle>
        <h2 id={SCALE_HEADING_ID} tabIndex={-1} className="text-base font-semibold">
          <span className="sr-only">Situação na balança: </span>
          {HEADINGS[removal.status] ?? REMOVED_AT_SCALE}
        </h2>
      </AlertTitle>
      <AlertDescription className="flex flex-col gap-2 max-sm:text-base [&_p:not(:last-child)]:mb-0">
        <p>{sentence(removal, isOut)}</p>
        {cameBack(removal) ? <p>{CAME_BACK}</p> : null}
        {isOut ? <p>{OUT_OF_STOCK}</p> : null}
        {reviewing ? (
          <div className="flex flex-col gap-1.5">
            <span>Por que está aqui:</span>
            <ReviewReasons
              removal={removal}
              stockRejection={ticket.stock_rejection}
              monthClosed={REMOVED_IN_CLOSED_MONTH}
              consumedGuide={canUpdate ? CONSUMED_GUIDE : undefined}
            />
          </div>
        ) : null}
        {reviewing && showsLinkedReason(removal.reasons) ? null : <LinkedRecords links={removal.links} />}
        {linksNotRead(removal) ? <LinksNotRead /> : null}
        <RemovalReasonLine removal={removal} ticketCode={code} onOpen={onReason} />
        {decisions && canUpdate ? (
          <div className="mt-1 flex flex-col gap-2 sm:flex-row sm:flex-wrap">
            {decide.revert ? (
              <Button
                type="button"
                variant="outline"
                className="text-foreground max-sm:w-full"
                aria-label={`${ACCEPT_LABEL}: ticket ${code}`}
                onClick={() => onDecide("revert")}
              >
                {ACCEPT_LABEL}
              </Button>
            ) : null}
            <Button
              type="button"
              variant="outline"
              className="text-foreground max-sm:w-full"
              aria-label={`${keepLabel(removal)}: ticket ${code}`}
              onClick={() => onDecide("keep")}
            >
              {keepLabel(removal)}
            </Button>
            {decide.keep ? (
              <Button
                type="button"
                variant="outline"
                className="text-foreground max-sm:w-full"
                aria-label={`Corrigir ticket: ticket ${code}`}
                onClick={() => onDecide("keep-correct")}
              >
                Corrigir ticket
              </Button>
            ) : null}
          </div>
        ) : null}
        {decisions && !canUpdate ? <p>{ASK_TO_DECIDE}</p> : null}
        {reviewing ? (
          <p>
            Ver na fila: <TextLink href={REVIEW_PATH}>Balança: para revisar</TextLink>
          </p>
        ) : null}
        {extra}
      </AlertDescription>
    </Alert>
  );
}
