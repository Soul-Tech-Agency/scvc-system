import type { AdvanceReversal, ContractAdvance, ContractAdvanceMove, ContractAdvances } from "../api/contract-advances";
import { TITLE_ID } from "./factories";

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
