"use client";

import { EmptyValue } from "@/components/shared/formatted-values";
import { useCan } from "@/lib/account/active-company-context";
import type { Invoice, InvoiceOperation } from "@/lib/records/invoices";

import { OPERATION_LABELS, asInvoiceOperation, operationHref } from "../lib/labels";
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

export function OperationText({ target }: { target: OperationTarget | null }) {
  if (!target) return <EmptyValue />;
  if (!target.href) return <span>{target.label}</span>;
  return <TextLink href={target.href}>{target.label}</TextLink>;
}
