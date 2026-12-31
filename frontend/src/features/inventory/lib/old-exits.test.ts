import { describe, expect, it } from "vitest";

import type { KeptOldExit } from "../api/old-exits";
import { CORN_2025, CORN_2026, aKeptExit } from "../test/old-exits";
import { keptText, placeText, wouldLeaveText } from "./old-exits";

const plain = (text: string) => text.replace(/\u00a0/g, " ");

const CONTRACT = { ...CORN_2026, number: "901/2026" };

describe("keptText", () => {
  it.each<[string, Partial<KeptOldExit>]>([
    ["Só cabem 400,00 sc das 500,00 sc desta carga.", { reason: "partial", fits: 24_000_000 }],
    ["A venda está no contrato 901/2026, da safra Milho 2026.", { contracts: [CONTRACT] }],
    ["A venda está num contrato da safra Milho 2026.", { contracts: [{ ...CONTRACT, number: null }] }],
    [
      "A venda está no contrato 901/2026, da safra Milho 2026. A venda está no contrato 902/2026, da safra Milho 2026.",
      { contracts: [CONTRACT, { ...CONTRACT, number: "902/2026" }] },
    ],
    [
      "A safra Milho 2024 está fechada. Reabra o fechamento dela para mudar esta saída.",
      { reason: "closed_harvest", closed_harvest_id: "milho-2024", closed_harvest_name: "Milho 2024" },
    ],
    [
      "O mês 11/2026 está fechado. Reabra o mês para mudar esta saída.",
      { reason: "closed_month", closed_month: "2026-11" },
    ],
    ["O estoque ainda está registrando. Tente daqui a pouco.", { reason: "stock_working" }],
    ["A safra está fixada no ticket.", { reason: "harvest_fixed" }],
    [
      "Só cabem 400,00 sc das 500,00 sc desta carga. A venda está no contrato 901/2026, da safra Milho 2026.",
      { reason: "partial", fits: 24_000_000, contracts: [CONTRACT] },
    ],
  ])("says: %s", (said, kept) => {
    expect(plain(keptText(aKeptExit(kept)))).toBe(said);
  });
});

describe("the places of an old exit", () => {
  it("says how much each one gives, the grain sem safra and a removed safra too", () => {
    expect(
      plain(
        wouldLeaveText([
          { harvest_id: null, harvest_name: null, quantity: 3_000_000 },
          { harvest_id: "removida", harvest_name: null, quantity: 6_000_000 },
          { ...CORN_2025, quantity: 18_000_000 },
        ]),
      ),
    ).toBe("50,00 sc sem safra, 100,00 sc de uma safra removida e 300,00 sc de Milho 2025");
  });

  it("names one alone", () => {
    expect(placeText(CORN_2025)).toBe("Milho 2025");
    expect(placeText({ harvest_id: null, harvest_name: null })).toBe("Sem safra");
    expect(placeText({ harvest_id: "removida", harvest_name: null })).toBe("Safra removida");
  });
});
