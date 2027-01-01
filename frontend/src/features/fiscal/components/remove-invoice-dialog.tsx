"use client";

import { useQuery } from "@tanstack/react-query";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { formatCalendarDate } from "@/lib/formatters";
import { notify } from "@/lib/notify";
import type { Invoice } from "@/lib/records/invoices";

import { invoiceQueryOptions, useRemoveInvoice } from "../api/invoices";
import { OPERATION_SEE_LABELS, operationHref } from "../lib/labels";
import type { NotePurchase } from "../lib/note-import-fields";
import { livePurchaseOf } from "../lib/note-purchase";
import { useCanUndoPurchase } from "./operation-link";
import { REFRESH_LABEL } from "./page-parts";

export const REMOVE_INVOICE_TEXTS = {
  checking: "Conferindo se esta nota tem uma compra…",
  checkingFiles: "Conferindo os arquivos desta nota…",
  purchaseStays:
    "A compra desta nota continua valendo: o grão e a conta não mudam. Se ela não vale mais, estorne a compra.",
  inputPurchaseStays: (canUndo: boolean) =>
    `A compra desta nota continua valendo: o estoque e a conta não mudam. Se ela não vale mais, ${
      canUndo ? "estorne a compra" : "peça a quem pode estornar a compra"
    }.`,
  purchaseUndone:
    "A compra desta nota já foi desfeita, mas a conta dela ainda tem baixa. Remover a nota não muda o estoque nem a conta.",
  withoutKey:
    "Esta nota não tem chave de acesso: se for anexada de novo, entra como outra nota, sem os arquivos de hoje. Se ainda precisa deles, baixe-os antes.",
  confirm: "Remover",
  pending: "Removendo…",
  success: "Nota removida.",
} as const;

function keptLink(invoice: Invoice, purchase: NotePurchase | null, hasPurchase: boolean): string | null {
  if (!hasPurchase) return null;
  if ((purchase?.operation ?? invoice.operation) === "input_purchase") {
    if (!purchase?.id) return "ligada à compra, se ela foi registrada a partir desta nota e não for cancelada";
    if (!purchase.openedFromNote) return null;
  }
  if (purchase?.status === "reverted") return "ligada à compra, se a conta dela ainda tiver baixa";
  return "ligada à compra, se a compra ainda valer";
}

function removalText(invoice: Invoice, link: string | null, erasesFiles: boolean | undefined): string {
  const leaves = link ? "Ela sai da lista." : "Ela sai da lista e fica sem vínculo.";
  if (!invoice.retained_until) return leaves;
  const end = formatCalendarDate(invoice.retained_until);
  if (!invoice.retention_ended) {
    const kept = `${leaves} Os arquivos ficam guardados até ${end}.`;
    if (!invoice.access_key) return `${kept} ${REMOVE_INVOICE_TEXTS.withoutKey}`;
    const again = invoice.kind === "nfe" ? "importar ou anexar" : "anexar";
    return `${kept} Até lá, ${again} a nota de novo a traz de volta com os arquivos que já tinha, ${link ?? "sem vínculo"}.`;
  }
  const ended = `${leaves} O prazo de guarda desta nota terminou em ${end}`;
  if (erasesFiles === undefined) return `${ended}. Se ainda precisa dos arquivos, baixe-os antes.`;
  if (erasesFiles) {
    return `${ended}: os arquivos serão apagados em definitivo em até um dia. Esta ação não pode ser desfeita.`;
  }
  const kept = `${ended}; os arquivos continuam guardados.`;
  return invoice.access_key ? kept : `${kept} ${REMOVE_INVOICE_TEXTS.withoutKey}`;
}

export function RemoveInvoiceDialog({
  invoice,
  open,
  onOpenChange,
  onRemoved,
  onRefresh,
  onCloseAutoFocus,
}: {
  invoice: Invoice | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveInvoice();
  const canUndo = useCanUndoPurchase();
  const isPurchase = invoice?.operation === "purchase" || invoice?.operation === "input_purchase";
  const mayHavePurchase = invoice !== null && (invoice.operation === null || isPurchase);
  const detail = useQuery({
    ...invoiceQueryOptions(invoice?.id ?? ""),
    enabled: open && (mayHavePurchase || invoice?.retention_ended === true) && !remove.isPending,
  });
  const purchase = invoice ? livePurchaseOf(detail.data ?? invoice) : null;
  const hasPurchase = purchase !== null || (!detail.data && isPurchase);
  return (
    <ConfirmDialog
      open={open && invoice !== null}
      onOpenChange={onOpenChange}
      title={`Remover a nota ${invoice?.number ?? ""}?`}
      description={
        invoice
          ? removalText(invoice, keptLink(invoice, purchase, hasPurchase), detail.data?.purge_on_removal)
          : ""
      }
      confirmLabel={REMOVE_INVOICE_TEXTS.confirm}
      pendingLabel={REMOVE_INVOICE_TEXTS.pending}
      confirmDisabled={detail.isLoading}
      notice={
        detail.isLoading ? (
          <p role="status">{mayHavePurchase ? REMOVE_INVOICE_TEXTS.checking : REMOVE_INVOICE_TEXTS.checkingFiles}</p>
        ) : purchase ? (
          <p role="status">
            {`${
              purchase.status === "reverted"
                ? REMOVE_INVOICE_TEXTS.purchaseUndone
                : purchase.operation === "purchase"
                  ? REMOVE_INVOICE_TEXTS.purchaseStays
                  : REMOVE_INVOICE_TEXTS.inputPurchaseStays(canUndo(purchase))
            } `}
            {purchase.id ? (
              <TextLink href={operationHref(purchase.operation, purchase.id)}>{OPERATION_SEE_LABELS.purchase}</TextLink>
            ) : null}
          </p>
        ) : null
      }
      noticeDescribes
      codes={["invoice_issued", "conflict"]}
      codeHints={{
        conflict: (
          <Button
            type="button"
            variant="outline"
            size="sm"
            className="mt-2 text-foreground"
            onClick={() => {
              onRefresh();
              onOpenChange(false);
            }}
          >
            {REFRESH_LABEL}
          </Button>
        ),
      }}
      onConfirm={async () => {
        if (!invoice) return;
        await remove.mutateAsync(invoice.id);
        notify.success(REMOVE_INVOICE_TEXTS.success);
        onRemoved();
      }}
      onCloseAutoFocus={onCloseAutoFocus}
    />
  );
}
