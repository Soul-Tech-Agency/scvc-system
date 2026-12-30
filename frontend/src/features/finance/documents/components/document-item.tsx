"use client";

import { ChevronRight, Copy, ShieldAlert, TriangleAlert, Undo2 } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";

import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible";
import { Popover, PopoverContent, PopoverTrigger } from "@/components/ui/popover";
import { RowActions, type RowAction } from "@/features/finance/components/row-actions";
import { titleHref } from "@/features/finance/lib/paths";
import { maskDocument } from "@/lib/masks";
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from "@/components/ui/dialog";
import { errorMessage, isHandledByTheShell } from "@/lib/api/api-error";
import { formatFileSize } from "@/lib/files";
import { formatCalendarDate, formatMoney } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import { useQuery } from "@tanstack/react-query";

import { fetchPreviousVersions } from "../api/documents";
import type { DocumentLink, DocumentType, FinanceDocument } from "../api/types";
import { DOCUMENT_TEXTS, TYPE_LABELS, linkedToLine } from "../lib/labels";
import { invoicePath } from "../lib/paths";
import { AccessKeyLine } from "./access-key-line";
import { AttachDocumentDialog, type AttachTarget } from "./attach-document-dialog";
import { DocumentViewer, VIEWER_TEXTS, displayName, downloadDocument as downloadVersion, modeOf, openPdfInNewTab, useDocumentDownload } from "./document-viewer";
import { UnlinkDocumentDialog, unlinkPlace, type UnlinkTarget } from "./unlink-dialog";

export type DocumentContext = {
  attachTarget: AttachTarget;
  unlinkTarget: UnlinkTarget;
  ownLink: Pick<DocumentLink, "id"> | null;
  canChange: boolean;
  isOwner: boolean;
  reversed: boolean;
  settlementLabel: string | null;
};

export function viewButtonId(documentId: string): string {
  return `doc-view-${documentId}`;
}

export function focusDocumentView(documentId: string): void {
  let tries = 0;
  const attempt = () => {
    const element = window.document.getElementById(viewButtonId(documentId));
    if (element) element.focus();
    else if (tries < 20) {
      tries += 1;
      window.setTimeout(attempt, 100);
    }
  };
  window.setTimeout(attempt, 150);
}

export function summaryOf(type: DocumentType, fields: FinanceDocument["fields"]): string | null {
  if (!fields) return null;
  const text = (name: string) => (fields[name] === null || fields[name] === undefined || fields[name] === "" ? null : String(fields[name]));
  const date = (name: string) => (text(name) ? formatCalendarDate(text(name)) : null);
  const money = (name: string) => (typeof fields[name] === "number" ? formatMoney(fields[name] as number) : null);
  const join = (parts: (string | null)[]) => {
    const filled = parts.filter((part): part is string => part !== null);
    return filled.length > 0 ? filled.join(" · ") : null;
  };
  switch (type) {
    case "nota_fiscal": {
      const number = text("number");
      const series = text("series");
      return join([
        number ? `NF ${number}${series ? `, série ${series}` : ""}` : null,
        text("issuer_document") ? `Emitente ${maskDocument(text("issuer_document") ?? "")}` : null,
        date("issued_on"),
        money("total"),
      ]);
    }
    case "boleto":
      return join([date("due_on") ? `Vence ${date("due_on")}` : null, money("amount"), text("beneficiary_name") ? `Beneficiário ${text("beneficiary_name")}` : null]);
    case "comprovante":
    case "recibo":
      return join([date("paid_on"), money("amount"), text("bank"), text("transaction_id") ? `Transação ${text("transaction_id")}` : null]);
    case "cupom":
      return join([date("issued_on"), money("amount"), text("establishment_name")]);
    default:
      return null;
  }
}

function hrefOfLink(link: DocumentLink): string | null {
  return link.title_id ? titleHref(link.title_id, link.title_kind ?? "payable") : null;
}

function LinksPopover({ document }: { document: FinanceDocument }) {
  const accounts = document.links.filter((link) => link.target === "title").length;
  const line = linkedToLine(accounts, document.links.length - accounts);
  if (!line || document.links.length < 2) return null;
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button type="button" variant="ghost" size="sm" className="self-start max-md:h-11">
          {line}
          <span className="sr-only">. {DOCUMENT_TEXTS.linksTitle}</span>
        </Button>
      </PopoverTrigger>
      <PopoverContent align="start" className="flex w-80 max-w-[calc(100vw-2rem)] flex-col gap-2">
        <LinkList document={document} />
      </PopoverContent>
    </Popover>
  );
}

function LinkList({ document }: { document: FinanceDocument }) {
  return (
    <ul className="flex flex-col gap-1 text-sm" aria-label={DOCUMENT_TEXTS.linksTitle}>
      {document.links.map((link) => {
        const href = hrefOfLink(link);
        const label = link.label ?? (link.target === "settlement" ? "Baixa" : "Conta");
        return (
          <li key={link.id}>
            {href ? (
              <Link href={href} className="inline-flex items-center font-medium underline wrap-anywhere max-md:min-h-11">
                {label}
              </Link>
            ) : (
              label
            )}
            {link.settlement_reversed ? ` · ${DOCUMENT_TEXTS.reversed}` : ""}
          </li>
        );
      })}
    </ul>
  );
}

function PreviousVersions({ document }: { document: FinanceDocument }) {
  const [open, setOpen] = useState(false);
  const count = document.previous_versions_count ?? 0;
  const versions = useQuery({
    queryKey: ["finance", "documents", "versions", document.id, count],
    queryFn: ({ signal }) => fetchPreviousVersions(document.id, signal),
    enabled: open,
  });
  if (count === 0) return null;
  return (
    <Collapsible open={open} onOpenChange={setOpen}>
      <CollapsibleTrigger asChild>
        <Button type="button" variant="ghost" size="sm" className="group self-start max-md:h-11">
          <ChevronRight aria-hidden="true" data-icon="inline-start" className="transition-transform group-data-[state=open]:rotate-90 motion-reduce:transition-none" />
          {`${DOCUMENT_TEXTS.versions} (${count})`}
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent>
        {versions.isPending ? <p role="status" className="pt-1 text-sm text-muted-foreground">{DOCUMENT_TEXTS.versionsLoading}</p> : null}
        {versions.isError ? (
          <p role="alert" className="flex flex-wrap items-center gap-2 pt-1 text-sm">
            {DOCUMENT_TEXTS.versionsError}
            <Button type="button" variant="outline" size="sm" className="max-md:h-11" onClick={() => void versions.refetch()}>
              {DOCUMENT_TEXTS.retry}
            </Button>
          </p>
        ) : null}
        <ul className="flex flex-col gap-2 pt-1 text-sm">
          {(versions.data ?? []).map((version) => (
            <li key={version.number} className="flex flex-wrap items-center justify-between gap-2">
              <span className="min-w-0 wrap-anywhere">
                {`${version.original_name ?? version.file_name} · ${formatFileSize(version.size_bytes)} · substituído em ${formatCalendarDate(version.superseded_at.slice(0, 10))}${version.superseded_by ? ` por ${version.superseded_by.name}` : ""}`}
              </span>
              <Button
                type="button"
                variant="outline"
                size="sm"
                className="max-md:h-11"
                onClick={() => void downloadVersion({ id: document.id, file_name: version.file_name }, version.number).catch((error: unknown) => {
                  if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
                })}
              >
                {DOCUMENT_TEXTS.download}
              </Button>
            </li>
          ))}
        </ul>
      </CollapsibleContent>
    </Collapsible>
  );
}

export function DocumentItem({ document, context, onChanged }: { document: FinanceDocument; context: DocumentContext; onChanged?: (next: FinanceDocument | null) => void }) {
  const mode = modeOf(document);
  const { download, pending: downloading, status } = useDocumentDownload(document);
  const [viewing, setViewing] = useState(false);
  const [editing, setEditing] = useState<"edit" | "replace" | null>(null);
  const [unlinking, setUnlinking] = useState(false);
  const [seeingLinks, setSeeingLinks] = useState(false);
  const [notice, setNotice] = useState("");
  const viewButton = useRef<HTMLButtonElement>(null);
  const unlinked = useRef(false);
  const reversed = context.reversed;
  const ofBill = context.unlinkTarget.kind === "card_bill_payment";
  const divergence = document.warnings.divergence;
  const duplicate = document.warnings.duplicates.length > 0;
  const summary = summaryOf(document.type, document.fields);
  const typeLabel = document.refund ? DOCUMENT_TEXTS.refund : TYPE_LABELS[document.type];
  const kept = document.refund === true && document.links.some((link) => link.settlement_reversed);
  const accessKey = typeof document.fields?.access_key === "string" ? document.fields.access_key : null;
  const unverified = document.signature !== undefined && document.signature !== null && document.signature !== "valid";
  const viewLabel = mode === "download" ? DOCUMENT_TEXTS.download : DOCUMENT_TEXTS.view;

  const open = async () => {
    setNotice("");
    if (mode === "image") {
      setViewing(true);
      return;
    }
    if (mode === "download") {
      await download();
      return;
    }
    try {
      if ((await openPdfInNewTab(document)) === "blocked") {
        notify.info(VIEWER_TEXTS.blocked);
      }
    } catch (error) {
      if (!isHandledByTheShell(error)) notify.error(errorMessage(error));
    }
  };

  const actions: RowAction[] = [
    { kind: "select", label: viewLabel, onSelect: () => void open() },
    ...(document.links.length > 0 ? ([{ kind: "select", label: DOCUMENT_TEXTS.linksTitle, onSelect: () => setSeeingLinks(true) }] as RowAction[]) : []),
    ...(context.canChange
      ? ([
          { kind: "select", label: "Editar campos", onSelect: () => setEditing("edit") },
          ...(kept
            ? []
            : [
                { kind: "select", label: "Substituir arquivo", onSelect: () => setEditing("replace") },
                {
                  kind: "select",
                  label: `Desvincular ${unlinkPlace(context.unlinkTarget)}`,
                  onSelect: () => setUnlinking(true),
                },
              ]),
        ] as RowAction[])
      : []),
  ];

  const dateOfCapture = document.captured_at ? formatCalendarDate(document.captured_at.slice(0, 10)) : null;

  return (
    <li className="flex flex-col gap-2 surface p-3">
      <div className="flex items-start justify-between gap-2 max-sm:flex-wrap">
        <div className="flex min-w-0 flex-1 flex-col">
          <span className="font-medium wrap-anywhere" title={displayName(document)}>
            {displayName(document)}
          </span>
          <span className="text-sm text-muted-foreground">
            {`${formatFileSize(document.current_version.size_bytes)} · enviado em ${formatCalendarDate(document.current_version.uploaded_at.slice(0, 10))}`}
            {dateOfCapture ? ` · ${DOCUMENT_TEXTS.capturedAt} ${dateOfCapture}` : ""}
          </span>
          {document.refund ? <span className="text-sm font-medium">{DOCUMENT_TEXTS.refund}</span> : null}
          {context.settlementLabel ? <span className="text-sm font-medium">{context.settlementLabel}</span> : null}
          {document.original_name && document.original_name !== document.file_name ? (
            <span className="text-xs text-muted-foreground wrap-anywhere">{`${DOCUMENT_TEXTS.downloadName}: ${document.file_name}`}</span>
          ) : null}
        </div>
        <div className="flex shrink-0 items-center gap-2 max-sm:w-full">
          <Button
            ref={viewButton}
            id={viewButtonId(document.id)}
            type="button"
            variant="outline"
            size="sm"
            disabled={downloading}
            aria-label={`${viewLabel} ${typeLabel}, ${displayName(document)}`}
            className="max-sm:h-11 max-sm:flex-1"
            onClick={() => void open()}
          >
            {downloading ? VIEWER_TEXTS.downloading : viewLabel}
          </Button>
          <RowActions label={`Ações do documento ${typeLabel}, ${displayName(document)}`} actions={actions} />
        </div>
      </div>
      {summary ? <p className="text-sm tabular-nums text-muted-foreground wrap-anywhere">{summary}</p> : null}
      {accessKey ? <AccessKeyLine value={accessKey} /> : null}
      {document.fiscal_invoice_id ? (
        <p className="text-sm">
          {"Esta nota já foi importada em "}
          <Link href={invoicePath(document.fiscal_invoice_id)} className="font-medium underline">
            Notas fiscais
          </Link>
          {"."}
        </p>
      ) : null}
      {document.description ? <p className="text-sm text-muted-foreground wrap-anywhere">{document.description}</p> : null}
      <div className="flex flex-col gap-2">
        {duplicate ? (
          <p className="flex flex-wrap items-center gap-2 text-sm">
            <Badge variant="warning"><Copy aria-hidden="true" />{DOCUMENT_TEXTS.duplicate}</Badge>
            <span>Este arquivo ou número de transação já está anexado em outra conta ou baixa da companhia.</span>
          </p>
        ) : null}
        {divergence && !reversed ? (
          <p className="flex flex-wrap items-center gap-2 text-sm">
            <Badge variant="warning"><TriangleAlert aria-hidden="true" />{DOCUMENT_TEXTS.divergence}</Badge>
            <span>
              {divergence.settlements.length <= 1
                ? `O comprovante diz ${formatMoney(divergence.amount)}; ${ofBill ? "o pagamento foi de" : "a baixa pagou"} ${formatMoney(divergence.linked_net_total)}.`
                : `O comprovante diz ${formatMoney(divergence.amount)}; as baixas ligadas a ele somam ${formatMoney(divergence.linked_net_total)}.`}
            </span>
          </p>
        ) : null}
        {reversed ? (
          <p className="flex flex-wrap items-center gap-2 text-sm">
            <Badge variant="secondary"><Undo2 aria-hidden="true" />{ofBill ? DOCUMENT_TEXTS.reversedPayment : DOCUMENT_TEXTS.reversed}</Badge>
            <span>{ofBill ? DOCUMENT_TEXTS.reversedPaymentExplained : DOCUMENT_TEXTS.reversedExplained}</span>
          </p>
        ) : null}
        {unverified ? (
          <p className="flex flex-wrap items-center gap-2 text-sm">
            <Badge variant="warning"><ShieldAlert aria-hidden="true" />{DOCUMENT_TEXTS.unverified}</Badge>
          </p>
        ) : null}
      </div>
      <LinksPopover document={document} />
      {context.isOwner ? <PreviousVersions document={document} /> : null}
      <p role="status" className="sr-only">{status || notice}</p>
      {mode === "image" ? (
        <DocumentViewer
          document={document}
          open={viewing}
          onClose={() => setViewing(false)}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            viewButton.current?.focus();
          }}
        />
      ) : null}
      {editing ? (
        <AttachDocumentDialog
          open
          onOpenChange={(next) => !next && setEditing(null)}
          target={context.attachTarget}
          description={TYPE_LABELS[document.type]}
          mode={{ kind: editing, document }}
          onAttached={(saved) => onChanged?.(saved)}
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            viewButton.current?.focus();
          }}
        />
      ) : null}
      <Dialog open={seeingLinks} onOpenChange={setSeeingLinks}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>{DOCUMENT_TEXTS.linksTitle}</DialogTitle>
            <DialogDescription className="wrap-anywhere">{displayName(document)}</DialogDescription>
          </DialogHeader>
          <LinkList document={document} />
        </DialogContent>
      </Dialog>
      <UnlinkDocumentDialog
        document={document}
        link={context.ownLink}
        target={context.unlinkTarget}
        open={unlinking}
        onOpenChange={setUnlinking}
        onCloseAutoFocus={(event) => {
          if (unlinked.current) event.preventDefault();
        }}
        onDone={() => {
          unlinked.current = true;
          setUnlinking(false);
          onChanged?.(null);
        }}
      />
    </li>
  );
}
