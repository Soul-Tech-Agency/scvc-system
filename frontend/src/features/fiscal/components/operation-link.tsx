"use client";

import { EmptyValue } from "@/components/shared/formatted-values";
import { useCan } from "@/lib/account/active-company-context";
import { formatDate } from "@/lib/formatters";
import type { Invoice, InvoiceOperation } from "@/lib/records/invoices";

import { undoneText } from "../api/operations";
import { OPERATION_LABELS, OPERATION_SEE_LABELS, asInvoiceOperation, operationHref } from "../lib/labels";
import type { NotePurchase } from "../lib/note-import-fields";
import type { ReadablePurchases } from "../lib/note-purchase";
import { TextLink } from "@/components/shared/text-link";

export type OperationTarget = {
  operation: InvoiceOperation;
  id: string;
  label: string;
  href: string | null;
};

export function useOperationTarget(): (invoice: Pick<Invoice, "operation" | "operation_id">) => OperationTarget | null {
  const readable: Readonly<Record<InvoiceOperation, boolean>> = {
    sale: useCan("sale:read"),
    purchase: useCan("purchase:read"),
    input_purchase: useCan("input_purchase:read"),
    freight: useCan("freight:read"),
  };
  return (invoice) => {
    const operation = asInvoiceOperation(invoice.operation);
    if (!operation || !invoice.operation_id) return null;
    return {
      operation,
      id: invoice.operation_id,
      label: OPERATION_LABELS[operation],
      href: readable[operation] ? operationHref(operation, invoice.operation_id) : null,
    };
  };
}

export function useReadablePurchases(): ReadablePurchases {
  return { purchase: useCan("purchase:read"), input_purchase: useCan("input_purchase:read") };
}

export function useCanUndoPurchase(): (purchase: NotePurchase) => boolean {
  const canReadInputPurchases = useCan("input_purchase:read");
  const canReadMovements = useCan("movement:read");
  const canReverse = useCan("movement:create");
  const canUndoInputPurchase = canReadInputPurchases && canReadMovements && canReverse;
  return (purchase) => purchase.operation === "purchase" || canUndoInputPurchase;
}

export function OperationText({ target }: { target: OperationTarget | null }) {
  if (!target) return <EmptyValue />;
  if (!target.href) return <span>{target.label}</span>;
  return <TextLink href={target.href}>{target.label}</TextLink>;
}

export function NotePurchaseText({ purchase }: { purchase: NotePurchase }) {
  if (!purchase.id) return <span>Esta nota já tem uma compra.</span>;
  return (
    <span className="flex flex-wrap gap-x-3 gap-y-1">
      <span className="tabular-nums">
        {`${purchase.operation === "purchase" ? "Compra" : OPERATION_LABELS.input_purchase} de ${formatDate(purchase.purchasedOn)}${undoneText(purchase.status ?? "")}`}
      </span>
      <TextLink href={operationHref(purchase.operation, purchase.id)}>{OPERATION_SEE_LABELS.purchase}</TextLink>
    </span>
  );
}
