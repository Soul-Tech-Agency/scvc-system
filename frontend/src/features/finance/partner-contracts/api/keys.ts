import type { PartnerContractListParams, SellerBalanceParams } from "./types";

const all = ["finance", "partner-contracts"] as const;

export const partnerContractKeys = {
  all,
  lists: () => [...all, "list"] as const,
  list: (params: PartnerContractListParams) => [...all, "list", params] as const,
  details: () => [...all, "detail"] as const,
  detail: (id: string) => [...all, "detail", id] as const,
  nextNumber: () => [...all, "next-number"] as const,
  sellers: () => [...all, "sellers"] as const,
  eligibleSellers: () => [...all, "eligible-sellers"] as const,
  sellerBalance: (params: SellerBalanceParams) => [...all, "seller-balance", params] as const,
  linkable: (withdrawalId: string) => [...all, "linkable", withdrawalId] as const,
};
