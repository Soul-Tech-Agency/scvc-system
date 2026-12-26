import type { operations } from "@/lib/api/schema";

export type PurchaseRequestListParams = NonNullable<operations["procurement_purchase_request_list"]["parameters"]["query"]>;

const ROOT = ["procurement"] as const;

export const procurementKeys = {
  all: ROOT,
  settings: () => [...ROOT, "settings"] as const,
  storeNames: (term: string) => [...ROOT, "store-names", term] as const,
  personNames: (term: string) => [...ROOT, "person-names", term] as const,
};

export const purchaseRequestKeys = {
  all: [...ROOT, "purchase-requests"] as const,
  lists: () => [...purchaseRequestKeys.all, "list"] as const,
  list: (params: PurchaseRequestListParams) => [...purchaseRequestKeys.lists(), params] as const,
  details: () => [...purchaseRequestKeys.all, "detail"] as const,
  detail: (id: string) => [...purchaseRequestKeys.details(), id] as const,
  quoteFiles: (id: string, quoteId: string) => [...purchaseRequestKeys.detail(id), "quotes", quoteId, "files"] as const,
  quoteFilePreview: (quoteId: string, fileId: string) => [...purchaseRequestKeys.all, "file-preview", quoteId, fileId] as const,
};
