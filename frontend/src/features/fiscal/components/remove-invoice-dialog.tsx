"use client";

import { useQuery } from "@tanstack/react-query";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { TextLink } from "@/components/shared/text-link";
import { Button } from "@/components/ui/button";
import { notify } from "@/lib/notify";
import type { Invoice } from "@/lib/records/invoices";

import { invoiceQueryOptions, useRemoveInvoice } from "../api/invoices";
import { OPERATION_SEE_LABELS, operationHref } from "../lib/labels";
import { livePurchaseOf } from "../lib/note-purchase";
import { REFRESH_LABEL } from "./page-parts";

export const REMOVE_INVOICE_TEXTS = {
  description:
    "Ela sai da lista de notas. Se ainda precisa guardar o XML, baixe-o antes. Esta ação não pode ser desfeita.",
  checking: "Conferindo se esta nota tem uma compra…",
  purchaseStays:
    "A compra desta nota continua valendo: o grão e a conta não mudam. Se ela não vale mais, estorne a compra.",
  confirm: "Remover",
  pending: "Removendo…",
  success: "Nota removida.",
} as const;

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
  const mayHavePurchase = invoice !== null && (invoice.operation === null || invoice.operation === "purchase");
  const detail = useQuery({
    ...invoiceQueryOptions(invoice?.id ?? ""),
    enabled: open && mayHavePurchase && !remove.isPending,
  });
  const purchase = invoice ? livePurchaseOf(detail.data ?? invoice) : null;
  return (
    <ConfirmDialog
      open={open && invoice !== null}
      onOpenChange={onOpenChange}
      title={`Remover a nota ${invoice?.number ?? ""}?`}
      description={REMOVE_INVOICE_TEXTS.description}
      confirmLabel={REMOVE_INVOICE_TEXTS.confirm}
      pendingLabel={REMOVE_INVOICE_TEXTS.pending}
      confirmDisabled={detail.isLoading}
      notice={
        detail.isLoading ? (
          <p role="status">{REMOVE_INVOICE_TEXTS.checking}</p>
        ) : purchase ? (
          <p role="status">
            {`${REMOVE_INVOICE_TEXTS.purchaseStays} `}
            {purchase.id ? (
              <TextLink href={operationHref("purchase", purchase.id)}>{OPERATION_SEE_LABELS.purchase}</TextLink>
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
