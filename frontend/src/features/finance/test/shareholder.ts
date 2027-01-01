import { http } from "@/test/msw/http";

import type {
  ShareholderFarm,
  ShareholderGrainDebtLine,
  ShareholderPaidBillLine,
  ShareholderPayableLine,
  ShareholderPosition,
  ShareholderPositionSummary,
} from "../api/shareholder-positions";

export const shareholderHttp = http;

export const PARTNER_ID = "0c000000-0000-4000-8000-000000000001";
export const PARTNER_NAME = "Magno Antônio Moreira Lemos";
export const MILHO_ID = "0c000000-0000-4000-8000-000000000030";
export const FARM_ID = "0c000000-0000-4000-8000-000000000040";
export const JOAO = { partner_id: "0c000000-0000-4000-8000-000000000041", partner_name: "João" };
export const MARIA = { partner_id: "0c000000-0000-4000-8000-000000000042", partner_name: "Maria" };

export function aSummary(overrides: Partial<ShareholderPositionSummary> = {}): ShareholderPositionSummary {
  return {
    partner_id: PARTNER_ID,
    partner_name: PARTNER_NAME,
    company_owes_total: 15000000,
    shareholder_owes_total: 23405980,
    net: -8405980,
    grain_value_missing: false,
    ...overrides,
  };
}

export function aPayable(overrides: Partial<ShareholderPayableLine> = {}): ShareholderPayableLine {
  return {
    title_id: "0c000000-0000-4000-8000-000000000010",
    description: "Compra de milho 16/09/2026",
    origin: "purchase",
    category_name: "Compra de grão",
    next_due_on: "2026-09-30",
    amount: 15000000,
    settled_amount: 0,
    reversed_amount: 0,
    open_amount: 15000000,
    purchase: {
      purchase_id: "0c000000-0000-4000-8000-000000000011",
      occurred_on: "2026-09-16",
      gross_value: 15248550,
      withheld: 248550,
      net_value: 15000000,
    },
    ...overrides,
  };
}

export function aPaidBill(overrides: Partial<ShareholderPaidBillLine> = {}): ShareholderPaidBillLine {
  return {
    mark_id: "0c000000-0000-4000-8000-000000000020",
    title_id: "0c000000-0000-4000-8000-000000000021",
    payee_id: "0c000000-0000-4000-8000-000000000022",
    payee_name: "Copel",
    description: "Energia fazenda",
    last_settled_on: "2026-08-10",
    paid_amount: 4000000,
    marked_by_name: "Lauro",
    marked_at: "2026-12-11T14:00:00Z",
    ...overrides,
  };
}

export function aGrainLine(overrides: Partial<ShareholderGrainDebtLine> = {}): ShareholderGrainDebtLine {
  return {
    product_id: MILHO_ID,
    product_name: "Milho",
    harvest_id: "0c000000-0000-4000-8000-000000000031",
    harvest_name: "Milho safrinha 2026",
    quantity_grams: 194059800,
    reference_price: { price_per_sack: 6000, set_by_name: PARTNER_NAME, set_at: "2026-12-11T13:00:00Z" },
    reference_value: 19405980,
    ...overrides,
  };
}

export function aFarm(overrides: Partial<ShareholderFarm> = {}): ShareholderFarm {
  return {
    farm_company_id: FARM_ID,
    farm_name: "Fazenda Exemplo",
    by_cpf: JOAO,
    by_cpf_reason: null,
    choice: null,
    ...overrides,
  };
}

export function aFarmChoice(overrides: Partial<NonNullable<ShareholderFarm["choice"]>> = {}) {
  return { ...MARIA, in_force: true, linked_by_name: "Ana", linked_at: "2026-12-30T18:00:00Z", ...overrides };
}

export function aPosition(overrides: Partial<ShareholderPosition> = {}): ShareholderPosition {
  return {
    partner_id: PARTNER_ID,
    partner_name: PARTNER_NAME,
    as_of: "2026-12-11",
    company_owes: {
      total: 15000000,
      ledger_balance: null,
      open_payables_truncated: false,
      open_payables: [aPayable()],
    },
    shareholder_owes: {
      total: 23405980,
      paid_bills: { total: 4000000, truncated: false, items: [aPaidBill()] },
      open_receivables: { total: 0, truncated: false, items: [] },
      grain_debts: { total_value: 19405980, truncated: false, items: [aGrainLine()] },
    },
    net: { amount: -8405980, grain_value_missing: false },
    not_charged: [],
    not_charged_truncated: false,
    ...overrides,
  };
}

export function aZeroPosition(): ShareholderPosition {
  return aPosition({
    company_owes: { total: 0, ledger_balance: null, open_payables_truncated: false, open_payables: [] },
    shareholder_owes: {
      total: 0,
      paid_bills: { total: 0, truncated: false, items: [] },
      open_receivables: { total: 0, truncated: false, items: [] },
      grain_debts: { total_value: 0, truncated: false, items: [] },
    },
    net: { amount: 0, grain_value_missing: false },
  });
}

export function failure(status: number, code: string, message: string, field?: string): Response {
  return Response.json({ error: { code, message, ...(field ? { field } : {}) } }, { status });
}

export function aPositionWithReturns(): ShareholderPosition {
  const base = aPosition();
  const line = { last_settled_on: "2026-11-20" };
  return aPosition({
    company_owes: {
      ...base.company_owes,
      total: 15040000,
      to_return: {
        total: 40000,
        truncated: false,
        items: [{ ...line, title_id: "0c000000-0000-4000-8000-000000000051", description: "Venda de milho", amount: 40000 }],
      },
    },
    shareholder_owes: {
      ...base.shareholder_owes,
      total: 23465980,
      to_return: {
        total: 60000,
        truncated: false,
        items: [{ ...line, title_id: "0c000000-0000-4000-8000-000000000052", description: "Compra de soja", amount: 60000 }],
      },
    },
    net: { amount: -8425980, grain_value_missing: false },
  });
}

export function aPositionWithAdvances(contracts = true): ShareholderPosition {
  const base = aPosition();
  const contract = (id: string, number: string) =>
    contracts ? { contract_id: id, contract_number: number } : { contract_id: null, contract_number: null };
  return aPosition({
    shareholder_owes: {
      ...base.shareholder_owes,
      total: 25905980,
      advances: {
        total: 2500000,
        truncated: false,
        items: [
          { ...contract("0c000000-0000-4000-8000-000000000041", "012/2027"), status: "open", balance: 2000000 },
          { ...contract("0c000000-0000-4000-8000-000000000042", "009/2027"), status: "closed", balance: 500000 },
        ],
      },
    },
    net: { amount: -10905980, grain_value_missing: false },
  });
}
