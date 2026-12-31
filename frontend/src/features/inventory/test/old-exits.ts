import type { KeptOldExit, OldExit } from "../api/old-exits";

export const CORN_2023 = { harvest_id: "milho-2023", harvest_name: "Milho 2023" };
export const CORN_2024 = { harvest_id: "milho-2024", harvest_name: "Milho 2024" };
export const CORN_2025 = { harvest_id: "milho-2025", harvest_name: "Milho 2025" };
export const CORN_2026 = { harvest_id: "milho-2026", harvest_name: "Milho 2026" };

export function anOldExit(overrides: Partial<OldExit> = {}): OldExit {
  return {
    ticket_id: "t48101",
    ticket_code: "48101",
    movement_id: "m48101",
    day: "2026-10-02",
    product_id: "milho",
    product_name: "Milho",
    owner_id: "joao",
    owner_name: "João",
    quantity: 30_000_000,
    ...CORN_2026,
    would_leave: [
      { ...CORN_2025, quantity: 18_000_000 },
      { ...CORN_2026, quantity: 12_000_000 },
    ],
    ...overrides,
  };
}

export function aKeptExit(overrides: Partial<KeptOldExit> = {}): KeptOldExit {
  return {
    exit: anOldExit(),
    reason: "contract",
    fits: null,
    closed_harvest_id: null,
    closed_harvest_name: null,
    closed_month: null,
    contracts: [],
    ...overrides,
  };
}
