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
import { formatCalendarDate } from "@/lib/formatters";

import type { InputPurchaseDraft } from "../api/input-purchases";
import type { PurchaseDraft } from "../api/purchases";
import { INVOICES_PATH, invoicePath } from "../documents/lib/paths";
import {
  NOTE_HAS_TICKET,
  NOTE_SALE_HAS_PURCHASE,
  SALE_TRIPS_TEXTS,
  suppliesFutureText,
} from "../lib/input-purchase-from-note";
import { isNotFound } from "../lib/page-errors";
import { inputPurchasePath, purchaseFromNotePath, purchasePath, ticketPath } from "../lib/paths";
import {
  NOTE_HAS_PURCHASE,
  NOTE_IN_USE_CODES,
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
  seeTicket: "Ver o ticket",
  item: "Item:",
  items: "Itens da nota:",
  noXml: "Sem XML",
  unverified: "Assinatura não verificada",
  weighedLoad:
    "Se esta carga passou na balança e o ticket já entrou no estoque, tire o ticket do estoque antes: senão ela entra duas vezes.",
  askToUntie: "Você não pode desligar a nota do ticket: peça a quem pode editar notas e ver tickets.",
  link: "Na página da nota, use “Vincular” ou, se ele não aparecer, “Editar”.",
  linkOrAsk: "Na página da nota, use “Vincular”. Se ele não aparecer, peça a quem pode editar notas e ver compras.",
  askToLink: "Para ligar a nota, peça a quem pode editar notas e ver compras.",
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

function useRefusedPurchasePath(error: unknown): string | null {
  const canReadPurchases = useCan("purchase:read");
  const canReadInputPurchases = useCan("input_purchase:read");
  const purchaseId = purchaseOfRefusedNote(error);
  if (purchaseId) return canReadPurchases ? purchasePath(purchaseId) : null;
  if (!canReadInputPurchases || !isApiError(error) || error.code !== NOTE_HAS_PURCHASE) return null;
  const { input_purchase_id: id } = error.details;
  return typeof id === "string" ? inputPurchasePath(id) : null;
}

function useRefusedTicketPath(error: unknown): string | null {
  const canReadTickets = useCan("ticket:read");
  if (!canReadTickets || !isApiError(error) || error.code !== NOTE_HAS_TICKET) return null;
  const { ticket_id: id } = error.details;
  return typeof id === "string" ? ticketPath(id) : null;
}

function useRefusalAdvice(error: unknown): string | null {
  const canEditNotes = useCan("invoice:update");
  const canReadTickets = useCan("ticket:read");
  const canReadPurchases = useCan("purchase:read");
  const canReadInputPurchases = useCan("input_purchase:read");
  if (!isApiError(error)) return null;
  if (error.code === NOTE_HAS_TICKET) return canEditNotes && canReadTickets ? null : TEXTS.askToUntie;
  if (error.code !== NOTE_SALE_HAS_PURCHASE) return null;
  if (!canEditNotes) return TEXTS.askToLink;
  return canReadPurchases && canReadInputPurchases ? TEXTS.link : TEXTS.linkOrAsk;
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
  const purchaseHref = useRefusedPurchasePath(error);
  const ticketHref = useRefusedTicketPath(error);
  const advice = useRefusalAdvice(error);
  const missing = isNotFound(error);
  if (!missing && !(isApiError(error) && error.status === 422)) {
    return <ErrorAlert message={reading ? TEXTS.reading : TEXTS.unreadable} onRetry={onRetry} />;
  }
  const button = "text-foreground max-md:h-11 max-md:w-full";
  return (
    <Alert variant="warning" role="status" {...(focused ? { ref: takeFocus, tabIndex: -1 } : {})}>
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex flex-col items-start gap-3">
        <span>{missing ? TEXTS.notFound : message}</span>
        {advice ? <span>{advice}</span> : null}
        <span className="flex flex-wrap gap-2 max-md:w-full">
          <Button asChild variant="outline" className={button}>
            <Link href={missing ? INVOICES_PATH : invoicePath(noteId)}>{missing ? TEXTS.list : TEXTS.back}</Link>
          </Button>
          {purchaseHref ? (
            <Button asChild variant="outline" className={button}>
              <Link href={purchaseHref}>{TEXTS.seePurchase}</Link>
            </Button>
          ) : null}
          {ticketHref ? (
            <Button asChild variant="outline" className={button}>
              <Link href={ticketHref}>{TEXTS.seeTicket}</Link>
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

function NoteMarks({ note }: { note: PurchaseDraft["note"] }) {
  const noXml = note.source === "pdf_typed";
  const unverified = note.source === "xml" && UNVERIFIED_SIGNATURES.includes(note.signature ?? "");
  if (!noXml && !unverified) return null;
  return (
    <span className="mt-1 flex flex-wrap gap-1">
      {noXml ? <StatusBadge variant="outline" icon={FileQuestion} label={TEXTS.noXml} /> : null}
      {unverified ? <StatusBadge variant="warning" icon={TriangleAlert} label={TEXTS.unverified} /> : null}
    </span>
  );
}

function FutureDeliveryAlert({ text }: { text: string | null }) {
  if (!text) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription>{text}</AlertDescription>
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
          <NoteMarks note={note} />
          {forContract ? <span>{TEXTS.onlyContract}</span> : null}
        </AlertDescription>
      </Alert>
      <FutureDeliveryAlert text={future} />
    </>
  );
}

type Trip = NonNullable<InputPurchaseDraft["trips_in_purchases"]>[number];

function TripPurchase({ trip }: { trip: Trip }) {
  const isGrain = trip.purchase_kind === "purchase";
  const text = `Nota ${trip.note_number}: compra ${isGrain ? "" : "de insumos "}de ${formatCalendarDate(trip.purchased_on)}`;
  if (trip.purchase_id === null) return text;
  const path = isGrain ? purchasePath : inputPurchasePath;
  return <OtherTabLink href={path(trip.purchase_id)}>{text}</OtherTabLink>;
}

function TripsInPurchasesAlert({ trips }: { trips: readonly Trip[] }) {
  if (trips.length === 0) return null;
  return (
    <Alert variant="warning" role="status">
      <TriangleAlert aria-hidden="true" />
      <AlertDescription className="flex min-w-0 flex-col items-start gap-1 wrap-anywhere">
        <span>{SALE_TRIPS_TEXTS.opening}</span>
        <ul className="list-disc pl-5">
          {trips.map((trip, index) => (
            <li key={index}>
              <TripPurchase trip={trip} />
            </li>
          ))}
        </ul>
        <span>{SALE_TRIPS_TEXTS.advice}</span>
      </AlertDescription>
    </Alert>
  );
}

export function SuppliesNoteNotice({
  draft,
  nothingSaved,
  weighs,
  entersWhole,
}: {
  draft: InputPurchaseDraft;
  nothingSaved: boolean;
  weighs: boolean;
  entersWhole: boolean;
}) {
  const { note } = draft;
  return (
    <>
      <Alert variant="info" role="status">
        <Info aria-hidden="true" />
        <AlertDescription className="flex min-w-0 flex-col items-start gap-1 tabular-nums wrap-anywhere">
          <span>{filledByNoteText(note, null, nothingSaved)}</span>
          {draft.items_state !== "read" ? <span>{unreadableItemsText(draft)}</span> : null}
          {note.nature ? <span>{`Natureza: ${note.nature}`}</span> : null}
          <NoteMarks note={note} />
          {weighs ? <span>{TEXTS.weighedLoad}</span> : null}
        </AlertDescription>
      </Alert>
      <FutureDeliveryAlert text={suppliesFutureText(draft, entersWhole)} />
      <TripsInPurchasesAlert trips={draft.trips_in_purchases ?? []} />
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

const NOTE_REFUSALS: readonly string[] = [
  ...NOTE_IN_USE_CODES,
  NOTE_HAS_TICKET,
  NOTE_SALE_HAS_PURCHASE,
  "fiscal_note_is_entry",
];

export function RefusedNoteLinks({ noteId, refusal }: { noteId: string; refusal: unknown }) {
  const { errors } = useFormState();
  const purchaseHref = useRefusedPurchasePath(refusal);
  const ticketHref = useRefusedTicketPath(refusal);
  const advice = useRefusalAdvice(refusal);
  if (!isApiError(refusal) || !NOTE_REFUSALS.includes(refusal.code) || errors.root?.api?.type !== refusal.code) return null;
  return (
    <div className="flex flex-col gap-1 text-sm">
      {advice ? <p>{advice}</p> : null}
      <p className="flex flex-wrap gap-x-4 gap-y-1">
        <OtherTabLink href={invoicePath(noteId)}>{TEXTS.back}</OtherTabLink>
        {purchaseHref ? <OtherTabLink href={purchaseHref}>{TEXTS.seePurchase}</OtherTabLink> : null}
        {ticketHref ? <OtherTabLink href={ticketHref}>{TEXTS.seeTicket}</OtherTabLink> : null}
      </p>
    </div>
  );
}
