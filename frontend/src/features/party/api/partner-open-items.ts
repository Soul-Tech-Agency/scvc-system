import { useQueries } from "@tanstack/react-query";
import { useState } from "react";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import { hasPermission } from "@/lib/permissions";

const OPEN = { status: "open", per_page: 1 } as const;
const PENDING = { status: "pending", per_page: 1 } as const;

export type PartnerOpenKind =
  | "balance"
  | "grain_debt"
  | "unpriced_purchase"
  | "unpriced_sale"
  | "withdrawal_without_fee"
  | "receivable"
  | "payable"
  | "contract"
  | "sale_contract"
  | "service_contract"
  | "seller_contract"
  | "buyer_contract";

export type PartnerOpenItem = { kind: PartnerOpenKind; count: number; amount?: number };

export type PartnerOpenCheck =
  | "stock"
  | "purchases"
  | "sales"
  | "withdrawals"
  | "titles"
  | "contracts"
  | "service_contracts"
  | "partner_contracts";

type Check = {
  name: PartnerOpenCheck;
  permission: string;
  onlyGrainMerchant?: boolean;
  read: (partnerId: string, signal: AbortSignal, isFarm: boolean) => Promise<PartnerOpenItem[]>;
};

const CHECKS: readonly Check[] = [
  {
    name: "stock",
    permission: "stock_balance:read",
    read: async (partnerId, signal) => {
      const totalOf = async (negative?: boolean) => {
        const query = { owner_id: partnerId, per_page: 1, negative };
        return dataOf(await api.GET("/stock-balances", { params: { query }, signal })).meta.total;
      };
      const [all, debts] = await Promise.all([totalOf(), totalOf(true)]);
      return [
        { kind: "balance", count: all - debts },
        { kind: "grain_debt", count: debts },
      ];
    },
  },
  {
    name: "purchases",
    permission: "purchase:read",
    onlyGrainMerchant: true,
    read: async (partnerId, signal) => {
      const query = { ...PENDING, producer_id: partnerId };
      const { meta } = dataOf(await api.GET("/purchases", { params: { query }, signal }));
      return [{ kind: "unpriced_purchase", count: meta.total }];
    },
  },
  {
    name: "sales",
    permission: "sale:read",
    read: async (partnerId, signal) => {
      const query = { ...PENDING, buyer_id: partnerId };
      const { meta } = dataOf(await api.GET("/sales", { params: { query }, signal }));
      return [{ kind: "unpriced_sale", count: meta.total }];
    },
  },
  {
    name: "withdrawals",
    permission: "withdrawal:read",
    onlyGrainMerchant: true,
    read: async (partnerId, signal) => {
      const query = { ...PENDING, producer_id: partnerId };
      const { meta } = dataOf(await api.GET("/withdrawals", { params: { query }, signal }));
      return [{ kind: "withdrawal_without_fee", count: meta.total }];
    },
  },
  {
    name: "titles",
    permission: "title:read",
    read: (partnerId, signal) =>
      Promise.all(
        (["receivable", "payable"] as const).map(async (kind) => {
          const query = { ...OPEN, partner_id: partnerId, kind };
          const { meta } = dataOf(await api.GET("/titles", { params: { query }, signal }));
          return { kind, count: meta.total, amount: meta.totals.open_amount };
        }),
      ),
  },
  {
    name: "contracts",
    permission: "contract:read",
    read: async (partnerId, signal, isFarm) => {
      const query = { ...OPEN, partner_id: partnerId, kind: isFarm ? "sale" : undefined };
      const { meta } = dataOf(await api.GET("/contracts", { params: { query }, signal }));
      return [{ kind: isFarm ? "sale_contract" : "contract", count: meta.total }];
    },
  },
  {
    name: "service_contracts",
    permission: "service_contract:read",
    onlyGrainMerchant: true,
    read: async (partnerId, signal) => {
      const query = { ...OPEN, partner_id: partnerId };
      const { meta } = dataOf(await api.GET("/service-contracts", { params: { query }, signal }));
      return [{ kind: "service_contract", count: meta.total }];
    },
  },
  {
    name: "partner_contracts",
    permission: "partner_contract:read",
    onlyGrainMerchant: true,
    read: (partnerId, signal) =>
      Promise.all(
        (["seller_contract", "buyer_contract"] as const).map(async (kind) => {
          const role = kind === "seller_contract" ? { seller_id: partnerId } : { buyer_id: partnerId };
          const query = { ...OPEN, ...role };
          const { meta } = dataOf(await api.GET("/partner-contracts", { params: { query }, signal }));
          return { kind, count: meta.total };
        }),
      ),
  },
];

export const partnerOpenItemKeys = {
  all: ["partner-open-items"] as const,
  check: (partnerId: string, opening: number, name: PartnerOpenCheck) =>
    [...partnerOpenItemKeys.all, partnerId, opening, name] as const,
};

export function usePartnerOpenItems(partnerId: string, open: boolean) {
  const active = useActiveCompany();
  const [opening, setOpening] = useState({ open, count: 0 });
  if (open !== opening.open) setOpening({ open, count: opening.count + (open ? 1 : 0) });

  const isFarm = active?.company.kind === "farm";
  const checks = CHECKS.filter(({ onlyGrainMerchant }) => !onlyGrainMerchant || !isFarm);
  const allowed = checks.filter(({ permission }) => hasPermission(active?.membership, permission));
  const results = useQueries({
    queries: allowed.map(({ name, read }) => ({
      queryKey: partnerOpenItemKeys.check(partnerId, opening.count, name),
      queryFn: ({ signal }: { signal: AbortSignal }) => read(partnerId, signal, isFarm),
      enabled: open,
      staleTime: 0,
      gcTime: 0,
      retry: false,
      networkMode: "always" as const,
    })),
  });

  const refused = checks.filter((check) => !allowed.includes(check)).map(({ name }) => name);
  const failed: PartnerOpenCheck[] = [];
  results.forEach(({ error }, index) => {
    if (error) (isForbidden(error) ? refused : failed).push(allowed[index].name);
  });

  return {
    items: results
      .flatMap((result) => (result.isSuccess ? result.data : []))
      .filter(({ count }) => count > 0),
    refused,
    failed,
    isChecking: results.some(({ isPending }) => isPending),
    isFarm,
    retry: () => {
      for (const result of results) if (result.isError) void result.refetch();
    },
  };
}
