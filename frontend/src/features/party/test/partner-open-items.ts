import { aStockBalance, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { PartnerOpenKind } from "../api/partner-open-items";

const AMOUNT_OF_ONE = 50_000;

export function serveOpenItems(open: Partial<Record<PartnerOpenKind, number>> = {}): string[] {
  const asked: string[] = [];
  const count = (kind: PartnerOpenKind) => open[kind] ?? 0;
  const meta = (kind: PartnerOpenKind) => ({ page: 1, per_page: 1, total: count(kind) });
  const balances = (kind: "balance" | "grain_debt") =>
    Array.from({ length: count(kind) }, () => aStockBalance({ negative: kind === "grain_debt" }));
  const queryOf = (request: Request) => {
    const { pathname, search, searchParams } = new URL(request.url);
    asked.push(pathname + search);
    return searchParams;
  };
  server.use(
    http.get("/stock-balances", ({ request, response }) => {
      queryOf(request);
      return response(200).json(pageOf([...balances("balance"), ...balances("grain_debt")]));
    }),
    http.get("/titles", ({ request, response }) => {
      const kind = queryOf(request).get("kind") === "payable" ? "payable" : "receivable";
      const totals = { open_amount: count(kind) * AMOUNT_OF_ONE, overdue_amount: 0 };
      return response(200).json({ data: [], meta: { ...meta(kind), totals } });
    }),
    http.get("/contracts", ({ request, response }) => {
      queryOf(request);
      return response(200).json({ data: [], meta: meta("contract") });
    }),
    http.get("/service-contracts", ({ request, response }) => {
      queryOf(request);
      return response(200).json({ data: [], meta: meta("service_contract") });
    }),
    http.get("/partner-contracts", ({ request, response }) => {
      const kind = queryOf(request).has("seller_id") ? "seller_contract" : "buyer_contract";
      return response(200).json({ data: [], meta: meta(kind) });
    }),
  );
  return asked;
}
