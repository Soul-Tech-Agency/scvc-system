import { describe, expect, it } from "vitest";

import type { TicketLink } from "../api/scale-removals";
import { aScaleRemoval } from "../test/factories";

import { cameBack, hasNfe, isOutOfStock, linkChips, linkTarget, reviewReasonText, stayingText } from "./scale-removal";

function link(kind: TicketLink["kind"], reference: string | null): TicketLink {
  return { kind, reference, record_id: null, detail: null };
}

describe("linkChips for harvest closings", () => {
  it("names the harvest when the API gives it", () => {
    expect(linkChips(link("harvest_closing", "Soja 2025/26"))).toEqual(["Fechamento da safra Soja 2025/26"]);
    expect(linkChips(link("closed_harvest", "Soja 2025/26"))).toEqual(["Safra Soja 2025/26 fechada"]);
  });

  it("reads without the name when the harvest was removed", () => {
    expect(linkChips(link("harvest_closing", null))).toEqual(["Fechamento de safra"]);
    expect(linkChips(link("closed_harvest", null))).toEqual(["Safra fechada"]);
  });
});

describe("linkChips for purchases and withdrawals", () => {
  it("names a purchase and opens it", () => {
    const purchase = { ...link("purchase", null), record_id: "p1" };
    expect(linkChips(purchase)).toEqual(["Compra"]);
    expect(linkTarget(purchase)).toEqual({ href: "/comercial/compras/p1", permission: "purchase:read" });
    expect(stayingText([purchase])).toBe("A compra continua; ajuste-o no registro de cada um.");
  });

  it("speaks of the fee title only when the withdrawal has one", () => {
    const plain = link("withdrawal", null);
    const charged = { ...plain, detail: { title_id: "t1" } };
    expect(linkChips(plain)).toEqual(["Retirada"]);
    expect(linkChips(charged)).toEqual(["Retirada com título da taxa"]);
    expect(stayingText([plain])).toBe("A retirada continua; ajuste-o no registro de cada um.");
    expect(stayingText([charged])).toBe("O título da taxa continua; ajuste-o no registro de cada um.");
  });
});

it.each([
  ["sale_invoiced", "A venda deste ticket tem nota fiscal autorizada ou em processamento. Cancele a nota antes de desfazer o lançamento."],
  ["title_has_settlements", "A conta da venda ou da retirada tem baixa. Estorne a baixa antes de estornar o ticket."],
  ["anything", "O estoque recusou o estorno: anything."],
])("says what to do when the stock refused the reversal with %s", (rejection, text) => {
  expect(reviewReasonText("stock_rejected", rejection)).toEqual({ text, known: true });
});

it("takes for issued here only a note that comes with its details", () => {
  const issued = { ...link("nfe", "1234"), detail: { number: "1234" } };
  expect(hasNfe([link("nfe", "4821")])).toBeNull();
  expect(hasNfe([link("nfe", "4821"), issued])).toBe(issued);
});

describe("an episode left in review", () => {
  it("is out of the stock only when it was reversed and not posted again", () => {
    const episode = { reversed_at: "2026-12-03T14:00:00Z" };
    expect(isOutOfStock({ stock_status: "reverted" }, episode)).toBe(true);
    expect(isOutOfStock({ stock_status: "posted" }, episode)).toBe(false);
    expect(isOutOfStock({ stock_status: "reverted" }, { reversed_at: null })).toBe(false);
  });

  it("came back to the scale when its history says so", () => {
    const events = [{ kind: "returned" }] as NonNullable<NonNullable<Parameters<typeof cameBack>[0]>["events"]>;
    expect(cameBack(aScaleRemoval({ events }))).toBe(true);
    expect(cameBack(aScaleRemoval({ events: null }))).toBe(false);
    const again = [{ kind: "detected" }, { kind: "returned" }, { kind: "detected" }, { kind: "to_review" }] as typeof events;
    expect(cameBack(aScaleRemoval({ events: again }))).toBe(false);
    expect(cameBack(aScaleRemoval({ events: [...again, ...events] }))).toBe(true);
    expect(cameBack(aScaleRemoval({ status: "kept", events }))).toBe(false);
  });
});
