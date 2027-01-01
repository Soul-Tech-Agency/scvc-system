"use client";

import { TriangleAlert } from "lucide-react";
import type { ReactNode } from "react";

import { AccessKey } from "@/components/shared/access-key";
import { DownloadButton } from "@/components/shared/download-button";
import { DateTime, Document, EmptyValue, FileSize, Money } from "@/components/shared/formatted-values";
import { InvoiceStatusBadge } from "@/components/shared/invoice-badges";
import { LabeledValue, LabeledValueList } from "@/components/shared/labeled-value";
import { StatusBadge } from "@/components/shared/status-badge";
import { Button } from "@/components/ui/button";
import {
  Table,
  TableBody,
  TableCaption,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
} from "@/components/ui/table";
import { useCan } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatDate } from "@/lib/formatters";
import { INVOICE_STATUSES, SALE_CHANGED_CODE, downloadInvoiceFile, type Invoice } from "@/lib/records/invoices";
import { TICKETS_PATH } from "@/lib/routes";
import { formatWeightKg } from "@/lib/units";
import { useMediaQuery } from "@/lib/use-media-query";

import type { DetailedInvoice } from "../api/invoices";
import { answersOf, type SefazAnswer } from "../lib/invoice-answers";
import {
  hasDanfe,
  hasReceivedPdf,
  hasReceivedXml,
  isIssued,
  fileOf,
} from "../lib/invoice-view";
import {
  INVOICE_KIND_LONG_LABELS,
  REMOVED_RULE_LABEL,
  SEFAZ_STEP_LABELS,
  asInvoiceKind,
  asSefazStep,
} from "../lib/labels";
import { signatureText } from "../import/row-model";
import { noteImportFields, type NoteImportFields } from "../lib/note-import-fields";
import { lostItsPurchase, notePurchaseOf } from "../lib/note-purchase";
import { NoOperationBadge } from "./fiscal-badges";
import { NotePurchaseText, OperationText, useOperationTarget, useReadablePurchases } from "./operation-link";
import { SectionHeading } from "./page-parts";
import { TextLink } from "@/components/shared/text-link";

export const LINK_VALUE_ID = "invoice-link-value";
export const TICKET_VALUE_ID = "invoice-ticket-value";

export const DETAIL_TEXTS = {
  note: "A nota",
  answers: "Respostas da SEFAZ",
  files: "Arquivos",
  accessKey: "Chave de acesso",
  kind: "Espécie",
  numberAndSeries: "Número e série",
  date: "Data",
  issuer: "Emitente",
  recipient: "Destinatário",
  total: "Total",
  environment: "Ambiente",
  rule: "Regra fiscal",
  operation: "Vínculo",
  linkTicket: "Ligar a um ticket",
  ticket: "Ticket",
  ticketRemoved: "Removido",
  ticketNowExit: "Agora é de saída",
  noFinalWeight: "sem peso final",
  authorizedXml: "XML da nota autorizada",
  danfe: "DANFE",
  receivedXml: "XML recebido",
  receivedPdf: "PDF recebido",
  downloadXml: "Baixar XML",
  downloadDanfe: "Baixar DANFE (PDF)",
  downloadPdf: "Baixar PDF",
  notYet: "Os arquivos ficam disponíveis quando a SEFAZ autorizar a nota.",
  keep: "A lei pede que a empresa guarde o XML de cada nota por 5 anos. Baixe e guarde os arquivos.",
} as const;

function NameAndDocument({ name, document }: { name: string | null; document: string | null }) {
  if (!name && !document) return <EmptyValue />;
  return (
    <span>
      {name ? <span>{name}</span> : null}
      {name && document ? " · " : null}
      {document ? <Document value={document} /> : null}
    </span>
  );
}

function signatureValue(fields: NoteImportFields): ReactNode {
  switch (fields.signature) {
    case "valid":
      return "Verificada";
    case "valid_legacy_chain":
      return "Verificada (cadeia ICP-Brasil antiga)";
    case "not_checked":
      return "Não conferida";
    case null:
      return null;
    default: {
      const kept = fields.signatureKeptByName !== null || fields.signatureKeptAt !== null;
      const who = fields.signatureKeptByName ?? "um membro";
      const when = fields.signatureKeptAt ? ` em ${formatDate(fields.signatureKeptAt)}` : "";
      return (
        <span className="flex flex-col gap-1">
          <span>{kept ? `Não verificada: mantida por ${who}${when}` : "Não verificada"}</span>
          <span className="text-muted-foreground">
            {signatureText({ signature: fields.signature, signature_problem: fields.signatureProblem })}
          </span>
        </span>
      );
    }
  }
}

function ImportedFacts({ invoice }: { invoice: Invoice }) {
  if (invoice.direction !== "received") return null;
  const fields = noteImportFields(invoice);
  const typed = fields.source === "pdf_typed";
  return (
    <>
      {fields.source ? (
        <LabeledValue
          label="Origem dos dados"
          value={typed ? "Digitados: sem XML" : "Lidos do XML"}
        />
      ) : null}
      {fields.source && !typed ? (
        <LabeledValue label="Assinatura digital" value={signatureValue(fields)} />
      ) : null}
      {fields.source === "xml" ? (
        <LabeledValue
          label="Protocolo no arquivo"
          value={
            fields.protocol
              ? `Protocolo informado no arquivo (não consultado na SEFAZ): ${fields.protocol}`
              : "Sem protocolo no arquivo"
          }
        />
      ) : null}
      {invoice.direction === "received" && fields.companyRole === "issuer" ? (
        <LabeledValue label="Quem é a empresa" value="Emitida por esta empresa" />
      ) : null}
    </>
  );
}

function LinkTicketButton({ onClick }: { onClick: () => void }) {
  return (
    <Button type="button" variant="outline" size="sm" onClick={onClick} className="max-md:h-11 max-sm:w-full">
      {DETAIL_TEXTS.linkTicket}
    </Button>
  );
}

function TicketText({ ticket }: { ticket: NonNullable<DetailedInvoice["ticket"]> }) {
  const name = `Ticket ${ticket.code}`;
  if (ticket.removed) {
    return (
      <span className="flex flex-wrap items-center gap-2">
        <span className="tabular-nums">{name}</span>
        <StatusBadge variant="warning" icon={TriangleAlert} label={DETAIL_TEXTS.ticketRemoved} />
      </span>
    );
  }
  const weight = ticket.weight_kg === null ? DETAIL_TEXTS.noFinalWeight : formatWeightKg(ticket.weight_kg);
  return (
    <span className="flex flex-wrap items-center gap-2">
      <TextLink href={`${TICKETS_PATH}/${ticket.id}`} className="tabular-nums">
        {`${name} · ${formatCalendarDate(ticket.day)} · ${weight}`}
      </TextLink>
      {ticket.inbound === false ? (
        <StatusBadge variant="warning" icon={TriangleAlert} label={DETAIL_TEXTS.ticketNowExit} />
      ) : null}
    </span>
  );
}

export function InvoiceFacts({
  invoice,
  linkNote,
  onLinkTicket,
  onTieTicket,
}: {
  invoice: DetailedInvoice;
  linkNote?: ReactNode;
  onLinkTicket?: () => void;
  onTieTicket?: () => void;
}) {
  const canReadRules = useCan("tax_rule:read");
  const readablePurchases = useReadablePurchases();
  const operationTarget = useOperationTarget();
  const kind = asInvoiceKind(invoice.kind);
  const issued = isIssued(invoice);
  const issue = invoice.issue;
  const ruleName = issue?.tax_rule_name ?? null;
  const purchase = notePurchaseOf(invoice);
  const target = lostItsPurchase(invoice, readablePurchases) ? null : operationTarget(invoice);
  return (
    <LabeledValueList>
      <LabeledValue label={DETAIL_TEXTS.accessKey} value={<AccessKey value={invoice.access_key} />} />
      <LabeledValue label={DETAIL_TEXTS.kind} value={kind ? INVOICE_KIND_LONG_LABELS[kind] : invoice.kind} />
      <LabeledValue
        label={DETAIL_TEXTS.numberAndSeries}
        value={
          <span className="tabular-nums">
            {invoice.series ? `${invoice.number} · série ${invoice.series}` : invoice.number}
          </span>
        }
      />
      <LabeledValue
        label={DETAIL_TEXTS.date}
        value={<span className="tabular-nums">{formatCalendarDate(invoice.issued_on)}</span>}
      />
      {invoice.late_remark ? <LabeledValue label="Observação" value={invoice.late_remark} /> : null}
      <LabeledValue
        label={DETAIL_TEXTS.issuer}
        value={<NameAndDocument name={invoice.issuer_name} document={invoice.issuer_document} />}
      />
      <LabeledValue
        label={DETAIL_TEXTS.recipient}
        value={
          <NameAndDocument
            name={issued ? invoice.recipient_name : null}
            document={invoice.recipient_document}
          />
        }
      />
      <LabeledValue label={DETAIL_TEXTS.total} value={<Money value={invoice.total} />} />
      <ImportedFacts invoice={invoice} />
      {issue ? (
        <>
          <LabeledValue
            label={DETAIL_TEXTS.environment}
            value={issue.environment === "production" ? "Produção" : "Homologação"}
          />
          <LabeledValue
            label={DETAIL_TEXTS.rule}
            value={
              ruleName === null ? (
                REMOVED_RULE_LABEL
              ) : canReadRules ? (
                <TextLink href={`/fiscal/regras/${issue.tax_rule_id}`}>{ruleName}</TextLink>
              ) : (
                ruleName
              )
            }
          />
        </>
      ) : null}
      <LabeledValue label={DETAIL_TEXTS.operation} value={
          <span id={LINK_VALUE_ID} tabIndex={-1} className="outline-none">
            {purchase ? (
              <NotePurchaseText purchase={purchase} />
            ) : target || invoice.direction !== "received" ? (
            <OperationText target={target} />
            ) : (
              <NoOperationBadge />
            )}
            {linkNote}
          </span>
        }
        action={onLinkTicket ? <LinkTicketButton onClick={onLinkTicket} /> : undefined}
      />
      {invoice.ticket || onTieTicket ? (
        <LabeledValue
          label={DETAIL_TEXTS.ticket}
          value={
            <span id={TICKET_VALUE_ID} tabIndex={-1} className="outline-none">
              {invoice.ticket ? <TicketText ticket={invoice.ticket} /> : <EmptyValue />}
            </span>
          }
          action={onTieTicket && !invoice.ticket ? <LinkTicketButton onClick={onTieTicket} /> : undefined}
        />
      ) : null}
    </LabeledValueList>
  );
}

function ResultBadge({ result }: { result: string }) {
  const status = INVOICE_STATUSES.find((item) => item === result);
  return status ? <InvoiceStatusBadge status={status} /> : <span>{result}</span>;
}

function stepLabel(step: string): string {
  const value = asSefazStep(step);
  return value ? SEFAZ_STEP_LABELS[value] : step;
}

export function SefazAnswers({ invoice }: { invoice: Invoice }) {
  const isWide = useMediaQuery("(min-width: 1024px)", true);
  const answers = answersOf(invoice).filter((answer) => answer.code !== SALE_CHANGED_CODE);
  if (answers.length === 0) return null;
  const key = (answer: SefazAnswer, index: number) => `${answer.answered_at}-${index}`;

  return (
    <section aria-labelledby="respostas-da-sefaz" className="flex flex-col gap-4">
      <SectionHeading id="respostas-da-sefaz">{DETAIL_TEXTS.answers}</SectionHeading>
      {isWide ? (
        <div className="surface overflow-clip">
          <Table>
            <TableCaption className="sr-only">{DETAIL_TEXTS.answers}</TableCaption>
            <TableHeader>
              <TableRow className="bg-muted hover:bg-muted">
                <TableHead scope="col">Quando</TableHead>
                <TableHead scope="col">Etapa</TableHead>
                <TableHead scope="col">Resultado</TableHead>
                <TableHead scope="col" className="text-right">
                  Código
                </TableHead>
                <TableHead scope="col">Mensagem</TableHead>
                <TableHead scope="col">Protocolo ou recibo</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {answers.map((answer, index) => (
                <TableRow key={key(answer, index)} className="align-top">
                  <TableCell className="whitespace-normal">
                    <DateTime value={answer.answered_at} format="seconds" />
                  </TableCell>
                  <TableCell className="whitespace-normal">{stepLabel(answer.step)}</TableCell>
                  <TableCell className="whitespace-normal">
                    <ResultBadge result={answer.result} />
                  </TableCell>
                  <TableCell className="text-right tabular-nums">{answer.code}</TableCell>
                  <TableCell className="whitespace-normal wrap-anywhere">{answer.message}</TableCell>
                  <TableCell className="whitespace-normal tabular-nums wrap-anywhere">
                    {answer.reference ?? <EmptyValue />}
                  </TableCell>
                </TableRow>
              ))}
            </TableBody>
          </Table>
        </div>
      ) : (
        <ul aria-label={DETAIL_TEXTS.answers} className="flex flex-col divide-y surface">
          {answers.map((answer, index) => (
            <li key={key(answer, index)} className="flex flex-col gap-1 p-3 text-sm">
              <span className="flex flex-wrap gap-x-2">
                <DateTime value={answer.answered_at} format="seconds" />
                <span>{stepLabel(answer.step)}</span>
              </span>
              <ResultBadge result={answer.result} />
              <span className="tabular-nums">{`${answer.code} · ${answer.message}`}</span>
              {answer.reference ? <span className="tabular-nums text-muted-foreground">{answer.reference}</span> : null}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function FileRow({ label, size, action }: { label: string; size?: number | null; action: ReactNode }) {
  return (
    <li className="flex flex-col gap-2 py-2 sm:flex-row sm:items-center sm:justify-between">
      <span>
        {label}
        {size != null ? (
          <>
            {" "}
            <span className="text-muted-foreground">
              (<FileSize bytes={size} />)
            </span>
          </>
        ) : null}
      </span>
      {action}
    </li>
  );
}

const DOWNLOAD_CLASSES = "max-md:w-full";

export function InvoiceFiles({ invoice }: { invoice: Invoice }) {
  const issued = isIssued(invoice);
  const xml = () => downloadInvoiceFile(invoice, "xml");
  const pdf = () => downloadInvoiceFile(invoice, "pdf");
  const receivedXml = fileOf(invoice, "received_xml");
  const receivedPdf = fileOf(invoice, "received_pdf");
  return (
    <section aria-labelledby="arquivos" className="flex flex-col gap-3">
      <SectionHeading id="arquivos">{DETAIL_TEXTS.files}</SectionHeading>
      {issued && !hasDanfe(invoice) ? (
        <p className="text-muted-foreground">{DETAIL_TEXTS.notYet}</p>
      ) : (
        <ul className="flex flex-col divide-y">
          {hasDanfe(invoice) ? (
            <>
              <FileRow
                label={DETAIL_TEXTS.authorizedXml}
                action={
                  <DownloadButton fetchFile={xml} className={DOWNLOAD_CLASSES}>
                    {DETAIL_TEXTS.downloadXml}
                  </DownloadButton>
                }
              />
              <FileRow
                label={DETAIL_TEXTS.danfe}
                action={
                  <DownloadButton fetchFile={pdf} className={DOWNLOAD_CLASSES}>
                    {DETAIL_TEXTS.downloadDanfe}
                  </DownloadButton>
                }
              />
            </>
          ) : null}
          {hasReceivedXml(invoice) ? (
            <FileRow
              label={DETAIL_TEXTS.receivedXml}
              size={receivedXml?.size}
              action={
                <DownloadButton fetchFile={xml} className={DOWNLOAD_CLASSES}>
                  {DETAIL_TEXTS.downloadXml}
                </DownloadButton>
              }
            />
          ) : null}
          {hasReceivedPdf(invoice) ? (
            <FileRow
              label={DETAIL_TEXTS.receivedPdf}
              size={receivedPdf?.size}
              action={
                <DownloadButton fetchFile={pdf} className={DOWNLOAD_CLASSES}>
                  {DETAIL_TEXTS.downloadPdf}
                </DownloadButton>
              }
            />
          ) : null}
        </ul>
      )}
      <p className="text-sm text-muted-foreground">{DETAIL_TEXTS.keep}</p>
    </section>
  );
}
