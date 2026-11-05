import type { PhoneChipSource } from "@/features/finance/lib/phone-chips";
import { hiddenChips } from "@/features/finance/lib/phone-chips";
import type { FilterChip } from "@/components/shared/filter-chips";

import type { DocumentListParams } from "../api/types";

type DocumentFilters = {
  comprovante: "sem" | "com" | null;
  nota: "sem" | "com" | null;
  divergencia: "com" | null;
};

export const DOCUMENT_FILTER_TEXTS = {
  receipt: {
    label: "Comprovante",
    all: "Todos",
    options: [
      { value: "sem", label: "Sem comprovante" },
      { value: "com", label: "Com comprovante" },
    ],
  },
  invoice: {
    label: "Nota fiscal",
    all: "Todas",
    options: [
      { value: "sem", label: "Sem nota fiscal" },
      { value: "com", label: "Com nota fiscal" },
    ],
  },
  mismatch: {
    label: "Divergência",
    all: "Todas",
    options: [{ value: "com", label: "Com divergência de valor" }],
  },
  emptyReceipt: "Nenhuma conta sem comprovante com estes filtros.",
} as const;

/** URL values (sem/com) to the API's `receipt`, `invoice` and `mismatch` parameters. */
export function documentFilterParams(filters: DocumentFilters): DocumentListParams {
  return {
    ...(filters.comprovante ? { receipt: filters.comprovante === "sem" ? ("without" as const) : ("with" as const) } : {}),
    ...(filters.nota ? { invoice: filters.nota === "sem" ? ("without" as const) : ("with" as const) } : {}),
    ...(filters.divergencia ? { mismatch: "true" as const } : {}),
  };
}

export function documentFilterEmpty(filters: DocumentFilters): string | null {
  return filters.comprovante === "sem" ? DOCUMENT_FILTER_TEXTS.emptyReceipt : null;
}

export function documentFilterChips(
  filters: DocumentFilters,
  setFilters: (values: Partial<DocumentFilters>) => unknown,
): FilterChip[] {
  const sources: PhoneChipSource[] = [
    {
      key: "comprovante",
      label: DOCUMENT_FILTER_TEXTS.receipt.label,
      value: DOCUMENT_FILTER_TEXTS.receipt.options.find((option) => option.value === filters.comprovante)?.label ?? null,
      onRemove: () => void setFilters({ comprovante: null }),
    },
    {
      key: "nota",
      label: DOCUMENT_FILTER_TEXTS.invoice.label,
      value: DOCUMENT_FILTER_TEXTS.invoice.options.find((option) => option.value === filters.nota)?.label ?? null,
      onRemove: () => void setFilters({ nota: null }),
    },
    {
      key: "divergencia",
      label: DOCUMENT_FILTER_TEXTS.mismatch.label,
      value: filters.divergencia ? DOCUMENT_FILTER_TEXTS.mismatch.options[0].label : null,
      onRemove: () => void setFilters({ divergencia: null }),
    },
  ];
  return hiddenChips(sources);
}
