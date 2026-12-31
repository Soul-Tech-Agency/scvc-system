import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type {
  AdvanceReversal,
  BillAdvance,
  ContractAdvance,
  ContractAdvanceMove,
  ContractAdvances,
  LinkableTransaction,
} from "../api/contract-advances";
import { CONTRACT_ID, TITLE_ID, aTitle, anInstallment } from "./factories";

export const ADVANCE_ID = "01960000-0000-7000-8000-0000000000ad";

export const REVERSAL: AdvanceReversal = {
  at: "2026-03-20T15:00:00Z",
  by_name: "Bruno Exemplo",
  reason: "Lançado no contrato errado.",
};

export function anAdvance(overrides: Partial<ContractAdvance> = {}): ContractAdvance {
  return {
    id: ADVANCE_ID,
    paid_on: "2026-03-05",
    amount: 2_000_000,
    balance: 2_000_000,
    account_name: "Sicredi Principal",
    linked: false,
    notes: null,
    created_by_name: "Ana Exemplo",
    created_at: "2026-03-05T12:00:00Z",
    reversal: null,
    moves: [],
    ...overrides,
  };
}

export function anAdvanceMove(overrides: Partial<ContractAdvanceMove> = {}): ContractAdvanceMove {
  return {
    id: "m1",
    kind: "deduction",
    moved_on: "2026-03-08",
    amount: 500_000,
    title_id: TITLE_ID,
    account_name: null,
    reversal: null,
    ...overrides,
  };
}

export function advancesOf(...items: ContractAdvance[]): ContractAdvances {
  const live = items.filter((item) => !item.reversal);
  const moves = live.flatMap((item) => item.moves).filter((move) => !move.reversal);
  const sum = (rows: { amount: number }[]) => rows.reduce((total, row) => total + row.amount, 0);
  const advanced = sum(live);
  const deducted = sum(moves.filter((move) => move.kind === "deduction"));
  const returned = sum(moves.filter((move) => move.kind === "return"));
  return { advanced, deducted, returned, balance: advanced - deducted - returned, items };
}

export const ENTRY_ID = "01960000-0000-7000-8000-0000000000ae";

export function aLinkable(overrides: Partial<LinkableTransaction> = {}): LinkableTransaction {
  return {
    id: ENTRY_ID,
    occurred_on: "2026-01-10",
    description: "Adiantamento safra",
    amount: 2_000_000,
    account_name: "Sicredi Principal",
    category_name: "Compra de grão",
    ...overrides,
  };
}

export function serveLinkable(read: (query: URLSearchParams) => LinkableTransaction[], perPage = 20) {
  const asked: URLSearchParams[] = [];
  server.use(
    http.get("/contracts/{id}/advances/linkable-transactions", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      asked.push(query);
      const page = Number(query.get("page") ?? 1);
      const rows = read(query);
      return response(200).json({
        data: rows.slice((page - 1) * perPage, page * perPage),
        meta: { page, per_page: perPage, total: rows.length },
      });
    }),
  );
  return asked;
}

export function aBillAdvance(overrides: Partial<BillAdvance> = {}): BillAdvance {
  return {
    contract_id: CONTRACT_ID,
    contract_number: "012/2027",
    balance: 2_000_000,
    available: 2_000_000,
    tax_withheld: 0,
    items: [{ paid_on: "2027-02-05", balance: 2_000_000 }],
    ...overrides,
  };
}

export function aLoadBill(overrides: Parameters<typeof aTitle>[0] = {}) {
  return aTitle({
    description: "Compra de Soja em 10/02/2027",
    partner_name: "João",
    origin: "purchase",
    origin_id: "01960000-0000-7000-8000-000000000201",
    origin_status: "priced",
    amount: 4_800_000,
    open_amount: 4_800_000,
    installments: [anInstallment({ due_on: "2027-03-10", amount: 4_800_000, open: 4_800_000 })],
    contract_advance: aBillAdvance(),
    ...overrides,
  });
}
