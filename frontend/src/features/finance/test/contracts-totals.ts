import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { ContractsTotals, TotalsFigure, TotalsGroup, TotalsProduct, TotalsSide } from "../api/contracts-totals";
import type { Served } from "./helpers";

const SACK = 60_000;

export function aFigure(sacks: number, value: number | null = sacks * 10_000, unpricedSacks = 0): TotalsFigure {
  return { quantity: sacks * SACK, value, unpriced_quantity: unpricedSacks * SACK };
}

export function aSide(contracted: TotalsFigure, toMove: TotalsFigure = contracted): TotalsSide {
  return { contracted, to_move: toMove, by_value: { contracts: 0, value: 0 } };
}

export function aTotalsProduct(overrides: Partial<TotalsProduct> = {}): TotalsProduct {
  return {
    product_id: "00000000-0000-4000-8000-0000000000a1",
    product_name: "Soja",
    open: {
      sale: aSide(aFigure(4500, 490_800_00, 400), aFigure(3000, 310_800_00, 400)),
      purchase: aSide(aFigure(3500, 172_500_00, 2000), aFigure(2500, 57_500_00, 2000)),
    },
    closed: { sale: aFigure(0, 0), purchase: aFigure(800, 91_200_00) },
    situation: {
      contracted: { direction: "sale_over", difference: 1000 * SACK },
      to_move: { direction: "sale_over", difference: 500 * SACK },
    },
    has_closed: true,
    situation_unavailable: null,
    ...overrides,
  };
}

export function aTotalsGroup(overrides: Partial<TotalsGroup> = {}): TotalsGroup {
  return {
    harvest_id: "00000000-0000-4000-8000-0000000000b1",
    harvest_name: "Soja 2025/26",
    products: [aTotalsProduct()],
    ...overrides,
  };
}

export function serveContractsTotals(
  pick: (query: URLSearchParams) => ContractsTotals | { status: number },
): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    http.get("/finance/reports/contracts-totals", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      const answer = pick(query);
      if ("status" in answer && answer.status === 500) {
        return response(500).json({ error: { code: "internal", message: "Erro interno.", field: null } });
      }
      if ("status" in answer) {
        return response(403).json({ error: { code: "forbidden", message: "Sem permissão.", field: null } });
      }
      return response(200).json(answer);
    }),
  );
  return record;
}

export async function openTotals() {
  const { screen } = await import("@testing-library/react");
  const userEvent = (await import("@testing-library/user-event")).default;
  const trigger = await screen.findByRole("button", { name: "Ver totais dos contratos" });
  await userEvent.click(trigger);
}
