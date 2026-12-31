import { describe, expect, it } from "vitest";

import { valueOf } from "@/lib/grain-value";

import {
  barterQuantity,
  barterSentence,
  contractCountText,
  contractInSentence,
  contractShortName,
  contractTitle,
  deliveryEndOf,
  fixationDue,
  fixationDueText,
  paymentSentence,
  paymentShort,
  shortfallSuggestion,
  toDeliverOf,
  type ContractTerms,
} from "./contracts";
import { brasiliaMoment, brasiliaParts, isTime } from "./moment";
import { newContractPath, contractDeliveriesPath, contractPurchasePath } from "./paths";

function sentence(value: ContractTerms): string | null {
  return paymentSentence(value)?.replace(/\u00a0/g, " ") ?? null;
}

function terms(overrides: Partial<ContractTerms>): ContractTerms {
  return {
    kind: "purchase",
    pricing: "fixed",
    modality: "term",
    days: 30,
    dueOn: null,
    premium: null,
    ...overrides,
  };
}

describe("payment sentences", () => {
  it("tells a fixed purchase contract by its payment", () => {
    expect(sentence(terms({}))).toBe("Cada compra é paga 30 dias depois dela.");
    expect(sentence(terms({ days: 0 }))).toBe("Cada compra é paga no mesmo dia.");
    expect(sentence(terms({ days: null, dueOn: "2026-05-10" }))).toBe("Cada compra é paga em 10/05/2026.");
    expect(sentence(terms({ modality: "on_delivery", days: null }))).toBe("Cada compra é paga no dia dela.");
  });

  it("tells a purchase contract a fixar with the adicional", () => {
    const toBeFixed = terms({ pricing: "to_be_fixed", premium: 100 });
    expect(sentence({ ...toBeFixed, modality: "on_fixation", days: 10 })).toBe(
      "Cada fixação é uma compra, ao preço da última lousa lançada mais R$ 1,00 por saca, paga 10 dias depois dela.",
    );
    expect(sentence({ ...toBeFixed, modality: "on_delivery" })).toBe(
      "Cada compra é feita ao preço da última lousa lançada mais R$ 1,00 por saca e paga no dia dela.",
    );
    expect(sentence({ ...toBeFixed, days: 15 })).toBe(
      "Cada compra é feita ao preço da última lousa lançada mais R$ 1,00 por saca e paga 15 dias depois dela.",
    );
    expect(sentence({ ...toBeFixed, days: null, dueOn: "2026-05-10" })).toBe(
      "Cada compra é feita ao preço da última lousa lançada mais R$ 1,00 por saca e paga em 10/05/2026.",
    );
  });

  it("tells a sale contract, fixed or a fixar", () => {
    const sale = terms({ kind: "sale" });
    expect(sentence(sale)).toBe("Cada venda é cobrada 30 dias depois dela.");
    expect(sentence({ ...sale, days: null, dueOn: "2026-05-10" })).toBe("Cada venda é cobrada em 10/05/2026.");
    expect(sentence({ ...sale, modality: "on_delivery" })).toBe("Cada venda é cobrada no dia dela.");
    const toBeFixed = { ...sale, pricing: "to_be_fixed" as const };
    expect(sentence({ ...toBeFixed, modality: "on_fixation", days: 10 })).toBe(
      "Cada fixação gera uma cobrança, 10 dias depois dela.",
    );
    expect(sentence({ ...toBeFixed, modality: "on_delivery" })).toBe(
      "Cada fixação gera uma cobrança que vence no dia da fixação.",
    );
    expect(sentence({ ...toBeFixed, days: 10 })).toBe(
      "Cada fixação gera uma cobrança que vence 10 dias depois dela.",
    );
    expect(sentence({ ...toBeFixed, days: null, dueOn: "2026-05-10" })).toBe(
      "Cada fixação gera uma cobrança que vence em 10/05/2026, nunca antes da fixação.",
    );
  });

  it("writes the short form for the lists", () => {
    expect(paymentShort({ modality: "term", days: 30, dueOn: null })).toBe("A prazo · 30 dias");
    expect(paymentShort({ modality: "term", days: null, dueOn: "2026-05-10" })).toBe("A prazo · em 10/05/2026");
    expect(paymentShort({ modality: "on_fixation", days: 10, dueOn: null })).toBe("Por fixação · 10 dias");
    expect(paymentShort({ modality: "on_fixation", days: 0, dueOn: null })).toBe("Por fixação · no dia");
    expect(paymentShort({ modality: "on_delivery", days: null, dueOn: null })).toBe("Sobre rodas");
  });
});

describe("fixation due dates", () => {
  it("follows the modality and never falls before the fixation", () => {
    expect(fixationDueText(fixationDue({ modality: "on_fixation", days: 10, dueOn: null }, "2026-03-10"))).toBe(
      "que vence 10 dias depois da fixação (20/03/2026)",
    );
    expect(fixationDueText(fixationDue({ modality: "on_delivery", days: null, dueOn: null }, "2026-03-10"))).toBe(
      "que vence no dia da fixação (10/03/2026)",
    );
    expect(fixationDueText(fixationDue({ modality: "term", days: null, dueOn: "2026-04-01" }, "2026-03-10"))).toBe(
      "que vence em 01/04/2026",
    );
    expect(fixationDueText(fixationDue({ modality: "term", days: null, dueOn: "2026-03-01" }, "2026-03-10"))).toBe(
      "que vence no dia da fixação (10/03/2026)",
    );
  });
});

describe("grain values and moments", () => {
  it("values grams at a price per saca with integer math, half up", () => {
    expect(valueOf(60_000_000, 13_000)).toBe(13_000_000);
    expect(valueOf(30_000_000, 500)).toBe(250_000);
    expect(valueOf(30_000, 1)).toBe(1);
    expect(valueOf(29_999, 1)).toBe(0);
    expect(valueOf(30_000_000, -200)).toBe(-100_000);
  });

  it("builds moments in Brasília time", () => {
    expect(brasiliaMoment("2026-03-10", "14:00")).toBe("2026-03-10T14:00:00-03:00");
    expect(brasiliaParts("2026-03-10T17:00:00Z")).toEqual({ date: "2026-03-10", time: "14:00" });
    expect(isTime("23:59")).toBe(true);
    expect(isTime("24:00")).toBe(false);
  });

  it("names the contracts and their paths", () => {
    expect(contractTitle({ kind: "sale", number: null, partner_name: "Empresa B" })).toBe("Contrato de venda · Empresa B");
    expect(contractTitle({ kind: "sale", number: "004/2026", partner_name: "Empresa B" })).toBe(
      "Contrato de venda 004/2026 · Empresa B",
    );
    expect(contractTitle({ kind: "purchase", number: null, partner_name: null })).toBe(
      "Contrato de compra · Parceiro removido",
    );
    expect(contractInSentence({ kind: "sale", number: "004/2026", partner_name: "Empresa B" })).toBe(
      "o contrato de venda 004/2026 com Empresa B",
    );
    expect(contractInSentence({ kind: "sale", number: null, partner_name: "Empresa B" })).toBe(
      "o contrato de venda com Empresa B",
    );
    expect(contractShortName({ number: "004/2026", partner_name: "Empresa B" })).toBe("004/2026");
    expect(contractShortName({ number: null, partner_name: "Empresa B" })).toBe("Empresa B");
    expect(contractCountText(1)).toBe("1 contrato");
    expect(contractCountText(1400)).toBe("1.400 contratos");
    expect(newContractPath({ kind: "purchase", product: "p", harvest: "h" })).toBe(
      "/comercial/contratos/novo?tipo=purchase&produto=p&safra=h",
    );
    expect(contractDeliveriesPath("sale", "c")).toBe("/comercial/vendas?contrato=c&periodo=todos");
    expect(contractPurchasePath("c")).toBe("/comercial/compras/nova?contrato=c");
  });
});

describe("deliveryEndOf", () => {
  it("suggests the end of the harvest, never one before the start of the delivery", () => {
    const harvest = { ends_on: "2026-04-30" };
    expect(deliveryEndOf(harvest, "2026-03-01")).toBe("2026-04-30");
    expect(deliveryEndOf(harvest, "2026-04-30")).toBe("2026-04-30");
    expect(deliveryEndOf(harvest, "2026-05-01")).toBe("");
    expect(deliveryEndOf(harvest, "")).toBe("2026-04-30");
  });
});

describe("toDeliverOf", () => {
  it("never goes below 0, and stays unknown without a quantity", () => {
    expect(toDeliverOf({ quantity: 500, delivered: 200 })).toBe(300);
    expect(toDeliverOf({ quantity: 500, delivered: 600 })).toBe(0);
    expect(toDeliverOf({ quantity: null, delivered: 200 })).toBeNull();
  });
});

describe("shortfallSuggestion (CON-32)", () => {
  it("is the missing sacas times the lousa less the price", () => {
    expect(shortfallSuggestion(300 * 60_000, 11_000, 12_500)).toBe(450_000);
    expect(shortfallSuggestion(30_000, 11_000, 11_001)).toBe(1);
  });

  it.each([
    ["the lousa equal to the price", 11_000, 11_000],
    ["the lousa below the price", 11_000, 9_000],
    ["no price", null, 12_500],
    ["no lousa", 11_000, undefined],
  ])("is nothing with %s", (_case, price, lousa) => {
    expect(shortfallSuggestion(300 * 60_000, price, lousa)).toBeNull();
  });
});

describe("barter", () => {
  it("turns the inputs' total into sacas, to 2 places half up", () => {
    expect(barterQuantity(12_000_000, 12_000)).toBe(60_000_000);
    expect(barterQuantity(100, 300)).toBe(19_800);
    expect(barterQuantity(67, 200)).toBe(20_400);
    expect(barterQuantity(1, 200)).toBe(600);
    expect(barterQuantity(1, 201)).toBe(0);
  });

  it("prefixes the payment sentence", () => {
    const sentence = "Cada venda é cobrada no dia dela.";
    expect(barterSentence(60_000_000, 30_000_000, sentence)?.replace(/\u00a0/g, " ")).toBe(
      "As primeiras 1.000,00 sc pagam a troca, sem movimentar conta. As outras 500,00 sc: cada venda é cobrada no dia dela.",
    );
    expect(barterSentence(60_000_000, 0, sentence)).toBe(
      "Todas as sacas pagam a troca, sem movimentar conta. Se entregar mais que o contrato, o excedente segue: cada venda é cobrada no dia dela.",
    );
    expect(barterSentence(0, 30_000_000, sentence)).toBe(sentence);
    expect(barterSentence(60_000_000, 0, null)).toBeNull();
  });
});
