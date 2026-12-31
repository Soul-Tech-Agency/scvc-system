"use client";

import { CategorySelect } from "@/features/finance/components/category-select";
import { InvoicePage } from "@/features/fiscal/components/invoice-page";

export function InvoiceRoute({ id }: { id: string }) {
  return (
    <InvoicePage
      id={id}
      renderCategory={({ id: fieldId, value, onChange, kind, onBlur, ref, invalid }) => (
        <CategorySelect
          id={fieldId}
          value={value}
          onChange={onChange}
          kind={kind}
          onBlur={onBlur}
          ref={ref}
          aria-invalid={invalid || undefined}
        />
      )}
    />
  );
}
