"use client";

import { FileQuestion, Info, TriangleAlert } from "lucide-react";
import Link from "next/link";
import { useFormState } from "react-hook-form";

import { ErrorAlert } from "@/components/shared/error-state";
import { PARTNER_CREATE_HREF, PARTNER_CREATE_LABEL } from "@/components/shared/partner-combobox";
import { StatusBadge } from "@/components/shared/status-badge";
import { Alert, AlertDescription } from "@/components/ui/alert";
import { Button } from "@/components/ui/button";
import { useCan } from "@/lib/account/active-company-context";
import { errorMessage, isApiError } from "@/lib/api/api-error";

import type { PurchaseDraft } from "../api/purchases";
import { INVOICES_PATH, invoicePath } from "../documents/lib/paths";
import { isNotFound } from "../lib/page-errors";
import { purchaseFromNotePath, purchasePath } from "../lib/paths";
import {
  NOTE_HAS_PURCHASE,
  filledByNoteText,
  futureDeliveryText,
  noteItemText,
  unreadableItemsText,
} from "../lib/purchase-from-note";
import type { PurchaseTicket } from "../lib/purchase-from-ticket";
import { OtherTabLink } from "./purchase-above-balance";

const SHOWN_ITEMS = 20;
const UNVERIFIED_SIGNATURES = ["invalid", "absent", "valid_unchained"];

const TEXTS = {
  notFound: "Nota não encontrada.",
  unreadable: "Não foi possível carregar a nota.",
  reading: "Carregando…",
  back: "Voltar para a nota",
  list: "Ver as notas",
  seePurchase: "Ver a compra",
  item: "Item:",
  items: "Itens da nota:",
  noXml: "Sem XML",
  unverified: "Assinatura não verificada",
  onlyContract: "Salvar cria só o contrato. A compra de cada carga é registrada depois, quando ela chegar.",
};

function takeFocus(element: HTMLElement | null) {
  element?.focus();
}

export function purchaseOfRefusedNote(error: unknown): string | null {
  if (!isApiError(error) || error.code !== NOTE_HAS_PURCHASE) return null;
  const { purchase_id: id } = error.details;
  return typeof id === "string" ? id : null;
}

export function NoteNotOpened({
  noteId,
  error,
  message = errorMessage(error),
  reading,
  otherWay,
  focused = false,
  onRetry,
}: {
  noteId: string;
  error: unknown;
  message?: string;
  reading: boolean;
  otherWay?: { href: string; label: string } | null;
  focused?: boolean;
  onRetry: () => void;
}) {
  const canReadPurchases = useCan("purchase:read");
  const missing = isNotFound(error);
  if (!missing && !(isApiError(error) && error.status === 422)) {
    return <ErrorAlert message={reading ? TEXTS.reading : TEXTS.unreadable} onRetry={onRetry} />;
  }
  const purchaseId = canReadPurchases ? purchaseOfRefusedNote(error) : null;
  const button = "text-foreground max-md:h-11 max-md:w-full";
  return (
    <Alert variant="warning" role="status" {...(focused ? { ref: takeFocus, tabIndex: -1 } : {})}>
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <span>{missing ? TEXTS.notFound : message}</span>
        <span className="flex flex-wrap gap-2 max-md:w-full">
          <Button asChild variant="outline" className={button}>
            <Link href={missing ? INVOICES_PATH : invoicePath(noteId)}>{missing ? TEXTS.list : TEXTS.back}</Link>
          </Button>
          {purchaseId ? (
            <Button asChild variant="outline" className={button}>
              <Link href={purchasePath(purchaseId)}>{TEXTS.seePurchase}</Link>
            </Button>
          ) : null}
          {otherWay ? (
            <Button asChild variant="outline" className={button}>
              <Link href={otherWay.href}>{otherWay.label}</Link>
            </Button>
          ) : null}
        </span>
      </AlertDescription>
    </Alert>
  );
}

export function NoteNotice({
  draft,
  ticket,
  nothingSaved,
  forContract = false,
}: {
  draft: PurchaseDraft;
  ticket: PurchaseTicket | null;
  nothingSaved: boolean;
  forContract?: boolean;
}) {
  const { note, items } = draft;
  const future = forContract ? null : futureDeliveryText(draft);
  const noXml = note.source === "pdf_typed";
  const unverified = note.source === "xml" && UNVERIFIED_SIGNATURES.includes(note.signature ?? "");
  const hidden = items.length - SHOWN_ITEMS;
  return (
    <>
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription className="flex min-w-0 flex-col items-start gap-1 tabular-nums wrap-anywhere">
          <span>{filledByNoteText(note, ticket, nothingSaved, forContract ? "salvar" : "registrar")}</span>
          {draft.items_state !== "read" ? (
            <span>{unreadableItemsText(draft)}</span>
          ) : items.length === 1 ? (
            <span>{`${TEXTS.item} ${noteItemText(items[0])}`}</span>
          ) : (
            <>
              <span>{TEXTS.items}</span>
              <ul className="list-disc pl-5">
                {items.slice(0, SHOWN_ITEMS).map((item, index) => (
                  <li key={index}>{noteItemText(item)}</li>
                ))}
                {hidden > 0 ? <li>{`e mais ${hidden} ${hidden === 1 ? "item" : "itens"}`}</li> : null}
              </ul>
            </>
          )}
          {note.nature ? <span>{`Natureza: ${note.nature}`}</span> : null}
          {noXml || unverified ? (
            <span className="mt-1 flex flex-wrap gap-1">
              {noXml ? <StatusBadge variant="outline" icon={FileQuestion} label={TEXTS.noXml} /> : null}
              {unverified ? <StatusBadge variant="warning" icon={TriangleAlert} label={TEXTS.unverified} /> : null}
            </span>
          ) : null}
          {forContract ? <span>{TEXTS.onlyContract}</span> : null}
        </AlertDescription>
      </Alert>
      {future ? (
        <Alert variant="warning" role="status">
          <TriangleAlert aria-hidden="true" />
          <AlertDescription>{future}</AlertDescription>
        </Alert>
      ) : null}
    </>
  );
}

export function NoteIssuerLine({
  noteId,
  text,
  unknown,
  returnTo = purchaseFromNotePath(noteId),
}: {
  noteId: string;
  text: string;
  unknown: boolean;
  returnTo?: string;
}) {
  const canCreatePartners = useCan("partner:create");
  const query = new URLSearchParams({ nota: noteId, retorno: returnTo });
  return (
    <span className="flex flex-col items-start gap-1">
      <span className="wrap-anywhere">{text}</span>{" "}
      {unknown && canCreatePartners ? (
        <OtherTabLink href={`${PARTNER_CREATE_HREF}?${query.toString()}`}>{PARTNER_CREATE_LABEL}</OtherTabLink>
      ) : null}
    </span>
  );
}

export function PurchaseOfNoteLink({ purchaseId }: { purchaseId: string | null }) {
  const { errors } = useFormState();
  const canReadPurchases = useCan("purchase:read");
  if (!canReadPurchases || purchaseId === null || errors.root?.api?.type !== NOTE_HAS_PURCHASE) return null;
  return (
    <p className="text-sm">
      <OtherTabLink href={purchasePath(purchaseId)}>{TEXTS.seePurchase}</OtherTabLink>
    </p>
  );
}
