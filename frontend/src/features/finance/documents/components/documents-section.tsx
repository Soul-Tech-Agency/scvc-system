"use client";

import { Paperclip } from "lucide-react";
import Link from "next/link";
import { useRef, useState } from "react";

import { ErrorAlert } from "@/components/shared/error-state";
import { Button } from "@/components/ui/button";
import { Input } from "@/components/ui/input";
import { Skeleton } from "@/components/ui/skeleton";
import { useCan, useIsOwner } from "@/lib/account/active-company-context";
import { contractPath } from "@/features/finance/lib/paths";
import { formatCalendarDate } from "@/lib/formatters";

import { useTitleDocuments } from "../api/hooks";
import type { DocumentType, FinanceDocument, TitleDocuments } from "../api/types";
import { documentInfoOf, missingReceiptCount } from "../lib/info";
import {
  ACCOUNT_GROUP_ORDER,
  DOCUMENT_TEXTS,
  MAX_DOCUMENTS,
  OTHER_OF_SETTLEMENT_LABEL,
  SETTLEMENT_GROUP_ORDER,
  TYPE_LABELS,
} from "../lib/labels";
import { invoicePath } from "../lib/paths";
import { matchesName } from "../lib/normalize";
import { AttachDocumentDialog } from "./attach-document-dialog";
import { DocumentIndicatorLines } from "./document-indicators";
import { DocumentItem, focusDocumentView, type DocumentContext } from "./document-item";

export const SECTION_ID = "documentos";

export type SectionTitle = {
  id: string;
  description: string;
  kind: string;
  settlements: readonly unknown[];
} & { [field: string]: unknown };

export function countDocuments(data: TitleDocuments): number {
  const ids = new Set<string>(data.own.map((document) => document.id));
  for (const settlement of data.settlements) for (const document of settlement.documents) ids.add(document.id);
  return ids.size;
}

function groupBy(documents: readonly { document: FinanceDocument; settlementId: string | null }[], order: readonly DocumentType[]) {
  return order
    .map((type) => ({ type, items: documents.filter((entry) => entry.document.type === type) }))
    .filter((group) => group.items.length > 0);
}

export function DocumentsSection({ title: source }: { title: SectionTitle }) {
  const title = { ...source, kind: source.kind === "receivable" ? ("receivable" as const) : ("payable" as const) };
  const info = documentInfoOf(source);
  const canSettle = useCan("settlement:create");
  const canUpdate = useCan("title:update");
  const isOwner = useIsOwner();
  const restricted = info.documents_restricted;
  const query = useTitleDocuments(title.id, { enabled: !restricted });
  const [attaching, setAttaching] = useState(false);
  const [search, setSearch] = useState("");
  const heading = useRef<HTMLHeadingElement>(null);
  const canAttachTitle = isOwner || canSettle || canUpdate;
  const missingCount = missingReceiptCount(title.settlements);

  if (restricted) {
    return <DocumentIndicatorLines info={info} missingCount={missingCount} hasOwnInvoice={false} ready={false} />;
  }

  const data = query.data;
  const total = data ? countDocuments(data) : null;
  const own = data?.own ?? [];
  const full = own.length >= MAX_DOCUMENTS;
  const entries = [
    ...own.map((document) => ({ document, settlementId: null as string | null })),
    ...(data?.settlements ?? []).flatMap((settlement) => settlement.documents.map((document) => ({ document, settlementId: settlement.settlement_id }))),
  ];
  const shown = entries.filter((entry) => matchesName(search, [entry.document.original_name, entry.document.file_name, entry.document.description]));
  const accountEntries = shown.filter((entry) => entry.settlementId === null);
  const settlementEntries = shown.filter((entry) => entry.settlementId !== null);
  const reversedOf = (id: string | null) => data?.settlements.find((settlement) => settlement.settlement_id === id)?.reversed ?? false;
  const dateOf = (id: string) => {
    const date = (title.settlements as { id: string; settled_on?: string }[]).find((settlement) => settlement.id === id)?.settled_on;
    const fromDocs = data?.settlements.find((settlement) => settlement.settlement_id === id)?.settled_on;
    const value = date ?? fromDocs;
    return value ? formatCalendarDate(value) : "";
  };

  const parcelaOf = (id: string) => {
    const number = (title.settlements as { id: string; installment_number?: number }[]).find((each) => each.id === id)?.installment_number;
    return number ? `, parcela ${number}` : "";
  };

  const focusNeighbor = (documentId: string) => {
    const at = shown.findIndex((entry) => entry.document.id === documentId);
    const next = shown[at + 1] ?? shown[at - 1];
    if (next && next.document.id !== documentId) focusDocumentView(next.document.id);
    else heading.current?.focus();
  };

  const contextOf = (entry: { document: FinanceDocument; settlementId: string | null }): DocumentContext => {
    const settlementId = entry.settlementId;
    const date = settlementId ? dateOf(settlementId) : "";
    return {
      titleId: title.id,
      titleKind: title.kind,
      attachTarget: settlementId
        ? { kind: "settlement", id: settlementId, label: `Baixa de ${date}`, dateLabel: date }
        : { kind: "title", id: title.id, label: title.description },
      unlinkTarget: settlementId ? { kind: "settlement", dateLabel: date } : { kind: "title" },
      ownLink:
        entry.document.links.find((link) => (settlementId ? link.settlement_id === settlementId : link.target === "title" && link.title_id === title.id)) ?? null,
      canChange: settlementId ? isOwner || canSettle : isOwner || canSettle || canUpdate,
      isOwner,
      reversed: reversedOf(settlementId),
      settlementLabel: settlementId ? `Baixa de ${date}${parcelaOf(settlementId)}` : null,
    };
  };

  const renderGroup = (label: string, items: { document: FinanceDocument; settlementId: string | null }[]) => (
    <div key={label} className="flex flex-col gap-2">
      <h3 className="text-sm font-semibold">{label}</h3>
      <ul className="flex flex-col gap-3">
        {items.map((entry) => (
          <DocumentItem
            key={`${entry.settlementId ?? "title"}-${entry.document.id}`}
            document={entry.document}
            context={contextOf(entry)}
            onChanged={(next) => {
              if (next) focusDocumentView(next.id);
              else focusNeighbor(entry.document.id);
            }}
          />
        ))}
      </ul>
    </div>
  );

  const offsets = (data?.settlements ?? []).filter((settlement) => settlement.offset !== null);

  return (
    <section id={SECTION_ID} aria-labelledby="documentos-titulo" className="flex flex-col gap-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h2
          id="documentos-titulo"
          ref={heading}
          tabIndex={-1}
          className="rounded-sm text-lg font-semibold focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-offset-2 focus-visible:ring-offset-background"
        >
          {total === null ? DOCUMENT_TEXTS.heading : `${DOCUMENT_TEXTS.heading} (${total})`}
        </h2>
        {canAttachTitle ? (
          <Button type="button" variant="outline" disabled={full} onClick={() => setAttaching(true)} className="max-sm:h-11 max-sm:w-full">
            <Paperclip aria-hidden="true" data-icon="inline-start" />
            {DOCUMENT_TEXTS.attach}
          </Button>
        ) : null}
      </div>
      {full && canAttachTitle ? <p className="text-sm text-muted-foreground">{DOCUMENT_TEXTS.limit}</p> : null}
      <DocumentIndicatorLines info={info} missingCount={missingCount} hasOwnInvoice={own.some((document) => document.type === "nota_fiscal")} ready={query.isSuccess} />
      {query.isPending ? (
        <div className="flex flex-col gap-2" role="status" aria-label="Carregando os documentos">
          <Skeleton className="h-18 w-3/5" />
          <Skeleton className="h-18 w-2/5" />
        </div>
      ) : query.isError ? (
        <ErrorAlert message={DOCUMENT_TEXTS.loadError} onRetry={() => void query.refetch()} />
      ) : total === 0 ? (
        <p className="text-sm text-muted-foreground">{DOCUMENT_TEXTS.none}</p>
      ) : (
        <>
          {total !== null && total >= 4 ? (
            <Input
              type="search"
              aria-label={DOCUMENT_TEXTS.search}
              placeholder={DOCUMENT_TEXTS.search}
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              className="max-md:h-11"
            />
          ) : null}
          {groupBy(accountEntries, ACCOUNT_GROUP_ORDER).map((group) => renderGroup(TYPE_LABELS[group.type], group.items))}
          {groupBy(settlementEntries, SETTLEMENT_GROUP_ORDER).map((group) =>
            renderGroup(group.type === "outro" ? OTHER_OF_SETTLEMENT_LABEL : TYPE_LABELS[group.type], group.items),
          )}
          {shown.length === 0 ? <p className="text-sm text-muted-foreground">Nenhum documento com esse nome.</p> : null}
        </>
      )}
      {offsets.map((settlement) => (
        <p key={settlement.settlement_id} className="flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
          <span className="font-medium text-foreground">{DOCUMENT_TEXTS.offset}</span>
          {settlement.offset ? (
            <>
              <Link href={contractPath(settlement.offset.contract_id)} className="font-medium underline">
                {settlement.offset.contract_number ? `Contrato ${settlement.offset.contract_number}` : "Ver contrato"}
              </Link>
              {settlement.offset.fiscal_notes.map((note, index, notes) => (
                <Link key={note.invoice_id} href={invoicePath(note.invoice_id)} className="font-medium underline">
                  {notes.length === 1 ? "Ver nota fiscal" : `Ver nota fiscal ${index + 1} de ${notes.length}`}
                </Link>
              ))}
            </>
          ) : null}
        </p>
      ))}
      {attaching ? (
        <AttachDocumentDialog
          open
          onOpenChange={(next) => !next && setAttaching(false)}
          target={{ kind: "title", id: title.id, label: title.description }}
          description={`${title.kind === "payable" ? "Conta a pagar" : "Conta a receber"}`}
          existingCount={own.length}
          onAttached={(created) => {
            if (created) focusDocumentView(created.id);
          }}
          onCloseAutoFocus={(event) => event.preventDefault()}
        />
      ) : null}
    </section>
  );
}

