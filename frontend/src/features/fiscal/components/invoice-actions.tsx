"use client";

import { DOWNLOADING_LABEL, useFileDownload } from "@/components/shared/download-button";
import { useCan } from "@/lib/account/active-company-context";
import { downloadInvoiceFile, type Invoice } from "@/lib/records/invoices";

import { OPERATION_SEE_LABELS } from "../lib/labels";
import { hasDanfe, hasReceivedPdf, hasXml, invoiceHref, isReceived } from "../lib/invoice-view";
import { useOperationTarget } from "./operation-link";
import { RowActions, type RowAction } from "./row-actions";

export const INVOICE_ACTION_LABELS = {
  see: "Ver nota",
  xml: "Baixar XML",
  danfe: "Baixar DANFE (PDF)",
  pdf: "Baixar PDF",
  edit: "Editar",
  history: "Ver histórico",
  remove: "Remover",
} as const;

export function useInvoiceDownloads(invoice: Pick<Invoice, "id" | "access_key">) {
  const xml = useFileDownload(() => downloadInvoiceFile(invoice, "xml"));
  const pdf = useFileDownload(() => downloadInvoiceFile(invoice, "pdf"));
  const pending = xml.pending || pdf.pending;
  const status = pending ? DOWNLOADING_LABEL : xml.status || pdf.status;
  return { xml, pdf, pending, status };
}

export function InvoiceRowActions({ invoice, onRemove }: { invoice: Invoice; onRemove: () => void }) {
  const canUpdate = useCan("invoice:update");
  const canDelete = useCan("invoice:delete");
  const canSeeHistory = useCan("change_record:read");
  const operationTarget = useOperationTarget();
  const downloads = useInvoiceDownloads(invoice);
  const received = isReceived(invoice);
  const target = operationTarget(invoice);
  const actions: RowAction[] = [
    { label: INVOICE_ACTION_LABELS.see, href: invoiceHref(invoice) },
    ...(hasXml(invoice)
      ? [{ label: INVOICE_ACTION_LABELS.xml, onSelect: () => void downloads.xml.download(), disabled: downloads.pending }]
      : []),
    ...(hasDanfe(invoice)
      ? [{ label: INVOICE_ACTION_LABELS.danfe, onSelect: () => void downloads.pdf.download(), disabled: downloads.pending }]
      : []),
    ...(hasReceivedPdf(invoice)
      ? [{ label: INVOICE_ACTION_LABELS.pdf, onSelect: () => void downloads.pdf.download(), disabled: downloads.pending }]
      : []),
    ...(received && canUpdate ? [{ label: INVOICE_ACTION_LABELS.edit, href: `${invoiceHref(invoice)}/editar` }] : []),
    ...(target?.href ? [{ label: OPERATION_SEE_LABELS[target.operation], href: target.href }] : []),
    ...(canSeeHistory
      ? [{ label: INVOICE_ACTION_LABELS.history, href: `/auditoria/alteracoes?entidade=invoice&registro=${invoice.id}` }]
      : []),
    ...(received && canDelete
      ? [{ label: INVOICE_ACTION_LABELS.remove, onSelect: onRemove, destructive: true as const }]
      : []),
  ];
  return (
    <>
      <RowActions label={`Ações da nota ${invoice.number}`} actions={actions} />
      <span role="status" className="sr-only">
        {downloads.status}
      </span>
    </>
  );
}
