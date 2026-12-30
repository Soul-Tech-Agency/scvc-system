import { useQueries } from "@tanstack/react-query";
import { useState } from "react";

import { useActiveCompany } from "@/lib/account/active-company-context";
import { isForbidden } from "@/lib/account/refresh-permissions";
import { api, dataOf } from "@/lib/api/client";
import { hasPermission } from "@/lib/permissions";

const MAX_PER_PAGE = 100;
const OPEN = { status: "open", per_page: 1 } as const;

export type PartnerOpenKind =
  | "balance"
  | "grain_debt"
  | "receivable"
  | "payable"
  | "contract"
  | "service_contract"
  | "seller_contract"
  | "buyer_contract";

export type PartnerOpenItem = { kind: PartnerOpenKind; count: number; amount?: number };

export type PartnerOpenCheck = "stock" | "titles" | "contracts" | "service_contracts" | "partner_contracts";

type Check = {
  name: PartnerOpenCheck;
  permission: string;
  onlyGrainMerchant?: boolean;
  read: (partnerId: string, signal: AbortSignal) => Promise<PartnerOpenItem[]>;
};

const CHECKS: readonly Check[] = [
  {
    name: "stock",
    permission: "stock_balance:read",
    read: async (partnerId, signal) => {
      const query = { owner_id: partnerId, per_page: MAX_PER_PAGE };
      const { data, meta } = dataOf(await api.GET("/stock-balances", { params: { query }, signal }));
      const debts = data.filter((balance) => balance.negative).length;
      return [
        { kind: "balance", count: meta.total - debts },
        { kind: "grain_debt", count: debts },
      ];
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
    read: async (partnerId, signal) => {
      const query = { ...OPEN, partner_id: partnerId };
      const { meta } = dataOf(await api.GET("/contracts", { params: { query }, signal }));
      return [{ kind: "contract", count: meta.total }];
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

  const checks = CHECKS.filter(
    ({ onlyGrainMerchant }) => !onlyGrainMerchant || active?.company.kind === "grain_merchant",
  );
  const allowed = checks.filter(({ permission }) => hasPermission(active?.membership, permission));
  const results = useQueries({
    queries: allowed.map(({ name, read }) => ({
      queryKey: partnerOpenItemKeys.check(partnerId, opening.count, name),
      queryFn: ({ signal }: { signal: AbortSignal }) => read(partnerId, signal),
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
    retry: () => {
      for (const result of results) if (result.isError) void result.refetch();
    },
  };
}
