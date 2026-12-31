"use client";

import { ConfirmDialog } from "@/components/shared/confirm-dialog";
import { Button } from "@/components/ui/button";
import { notify } from "@/lib/notify";
import type { Invoice } from "@/lib/records/invoices";

import { useRemoveInvoice } from "../api/invoices";
import { REFRESH_LABEL } from "./page-parts";

export const REMOVE_INVOICE_TEXTS = {
  description:
    "Ela sai da lista de notas. Se ainda precisa guardar o XML, baixe-o antes. Esta ação não pode ser desfeita.",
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
  invoice: Pick<Invoice, "id" | "number"> | null;
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onRemoved: () => void;
  onRefresh: () => void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const remove = useRemoveInvoice();
  return (
    <ConfirmDialog
      open={open && invoice !== null}
      onOpenChange={onOpenChange}
      title={`Remover a nota ${invoice?.number ?? ""}?`}
      description={REMOVE_INVOICE_TEXTS.description}
      confirmLabel={REMOVE_INVOICE_TEXTS.confirm}
      pendingLabel={REMOVE_INVOICE_TEXTS.pending}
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
