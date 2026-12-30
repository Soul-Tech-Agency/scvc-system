import { describe, expect, it } from "vitest";

import {
  FIXED_DATE_NOTE,
  fixationDue,
  fixationDueText,
  paymentSentence,
  paymentShort,
  type ContractTerms,
} from "./contracts";

const base: ContractTerms = {
  kind: "purchase",
  pricing: "fixed",
  modality: "term",
  days: 30,
  dueOn: null,
  premium: 100,
};

function sentence(overrides: Partial<ContractTerms>): string | null {
  return paymentSentence({ ...base, ...overrides })?.replace(/\u00a0/g, " ") ?? null;
}

describe("the sentence of the payment, row by row of contract-form.md", () => {
  it("tells a purchase at a fixed price", () => {
    expect(sentence({ modality: "term", days: 30 })).toBe("Cada compra é paga 30 dias depois dela.");
    expect(sentence({ modality: "term", days: null, dueOn: "2026-12-15" })).toBe("Cada compra é paga em 15/12/2026.");
    expect(sentence({ modality: "on_delivery", days: null })).toBe("Cada compra é paga no dia dela.");
  });

  it("tells a purchase a fixar with the adicional", () => {
    expect(sentence({ pricing: "to_be_fixed", modality: "on_fixation", days: 10 })).toBe(
      "Cada fixação é uma compra, ao preço da última lousa lançada mais R$ 1,00 por saca, paga 10 dias depois dela.",
    );
    expect(sentence({ pricing: "to_be_fixed", modality: "on_delivery", days: null })).toBe(
      "Cada compra é feita ao preço da última lousa lançada mais R$ 1,00 por saca e paga no dia dela.",
    );
    expect(sentence({ pricing: "to_be_fixed", modality: "term", days: 45 })).toBe(
      "Cada compra é feita ao preço da última lousa lançada mais R$ 1,00 por saca e paga 45 dias depois dela.",
    );
    expect(sentence({ pricing: "to_be_fixed", modality: "term", days: null, dueOn: "2026-12-15" })).toBe(
      "Cada compra é feita ao preço da última lousa lançada mais R$ 1,00 por saca e paga em 15/12/2026.",
    );
  });

  it("writes R$ 0,00 when the adicional is zero or absent", () => {
    expect(sentence({ pricing: "to_be_fixed", modality: "on_delivery", premium: 0, days: null })).toContain(
      "mais R$ 0,00 por saca",
    );
    expect(sentence({ pricing: "to_be_fixed", modality: "on_delivery", premium: null, days: null })).toContain(
      "mais R$ 0,00 por saca",
    );
  });

  it("tells the lousa of the day of a contract by value (#149)", () => {
    const byValue = { byValue: true, premium: 200 } as const;
    expect(sentence({ ...byValue, pricing: "to_be_fixed", modality: "term", days: 30 })).toBe(
      "Cada compra usa a lousa do dia mais R$ 2,00 por saca e é paga 30 dias depois dela.",
    );
    expect(sentence({ ...byValue, premium: 0, pricing: "to_be_fixed", modality: "on_delivery", days: null })).toBe(
      "Cada compra usa a lousa do dia e é paga no dia dela.",
    );
    expect(sentence({ ...byValue, kind: "sale", pricing: "board_price", modality: "term", days: null, dueOn: "2026-12-15" })).toBe(
      "Cada venda usa a lousa do dia mais R$ 2,00 por saca e é cobrada em 15/12/2026.",
    );
    expect(sentence({ ...byValue, pricing: "fixed", modality: "on_delivery", days: null })).toBe("Cada compra é paga no dia dela.");
  });

  it("tells a sale at a fixed price", () => {
    expect(sentence({ kind: "sale", modality: "term", days: 30 })).toBe("Cada venda é cobrada 30 dias depois dela.");
    expect(sentence({ kind: "sale", modality: "term", days: null, dueOn: "2026-12-15" })).toBe(
      "Cada venda é cobrada em 15/12/2026.",
    );
    expect(sentence({ kind: "sale", modality: "on_delivery", days: null })).toBe("Cada venda é cobrada no dia dela.");
  });

  it("tells a sale a fixar", () => {
    expect(sentence({ kind: "sale", pricing: "to_be_fixed", modality: "on_fixation", days: 10 })).toBe(
      "Cada fixação gera uma cobrança, 10 dias depois dela.",
    );
    expect(sentence({ kind: "sale", pricing: "to_be_fixed", modality: "on_delivery", days: null })).toBe(
      "Cada fixação gera uma cobrança que vence no dia da fixação.",
    );
    expect(sentence({ kind: "sale", pricing: "to_be_fixed", modality: "term", days: 10 })).toBe(
      "Cada fixação gera uma cobrança que vence 10 dias depois dela.",
    );
    expect(sentence({ kind: "sale", pricing: "to_be_fixed", modality: "term", days: null, dueOn: "2026-12-15" })).toBe(
      "Cada fixação gera uma cobrança que vence em 15/12/2026, nunca antes da fixação.",
    );
  });

  it("says no mesmo dia for zero days and 1 dia for one", () => {
    expect(sentence({ kind: "sale", pricing: "to_be_fixed", modality: "on_fixation", days: 0 })).toBe(
      "Cada fixação gera uma cobrança, no mesmo dia.",
    );
    expect(sentence({ modality: "term", days: 1 })).toBe("Cada compra é paga 1 dia depois dela.");
  });

  it("gives no sentence for the combination the form does not let through or when the days are missing", () => {
    expect(sentence({ pricing: "fixed", modality: "on_fixation" })).toBeNull();
    expect(sentence({ modality: "term", days: null, dueOn: null })).toBeNull();
    expect(sentence({ kind: "sale", pricing: "to_be_fixed", modality: "on_fixation", days: null })).toBeNull();
  });

  it("keeps the note of the fixed date in the words of the spec", () => {
    expect(FIXED_DATE_NOTE).toBe("Se a data já tiver passado quando a entrega acontecer, a conta vence no dia da entrega.");
  });
});

describe("the short form for the lists", () => {
  it("writes each modality", () => {
    expect(paymentShort({ modality: "term", days: 30, dueOn: null })).toBe("A prazo · 30 dias");
    expect(paymentShort({ modality: "term", days: null, dueOn: "2026-12-15" })).toBe("A prazo · em 15/12/2026");
    expect(paymentShort({ modality: "on_fixation", days: 10, dueOn: null })).toBe("Por fixação · 10 dias");
    expect(paymentShort({ modality: "on_fixation", days: 0, dueOn: null })).toBe("Por fixação · no dia");
    expect(paymentShort({ modality: "on_delivery", days: null, dueOn: null })).toBe("Sobre rodas");
  });
});

describe("when the conta of a fixation falls due", () => {
  it("adds the days of a por fixação or a prazo contract", () => {
    const due = fixationDue({ modality: "on_fixation", days: 10, dueOn: null }, "2026-03-10");
    expect(due).toEqual({ kind: "days", days: 10, on: "2026-03-20" });
    expect(fixationDueText(due)).toBe("que vence 10 dias depois da fixação (20/03/2026)");
  });

  it("crosses a month and a year end", () => {
    expect(fixationDue({ modality: "term", days: 30, dueOn: null }, "2026-12-20")).toEqual({
      kind: "days",
      days: 30,
      on: "2027-01-19",
    });
  });

  it("falls due the same day on sobre rodas and on zero days", () => {
    expect(fixationDueText(fixationDue({ modality: "on_delivery", days: null, dueOn: null }, "2026-03-10"))).toBe(
      "que vence no dia da fixação (10/03/2026)",
    );
    expect(fixationDue({ modality: "on_fixation", days: 0, dueOn: null }, "2026-03-10")).toEqual({
      kind: "same-day",
      on: "2026-03-10",
    });
  });

  it("uses the fixed date of the contract and never a date before the fixation", () => {
    expect(fixationDue({ modality: "term", days: null, dueOn: "2026-06-30" }, "2026-03-10")).toEqual({
      kind: "date",
      on: "2026-06-30",
    });
    expect(fixationDue({ modality: "term", days: null, dueOn: "2026-03-01" }, "2026-03-10")).toEqual({
      kind: "same-day",
      on: "2026-03-10",
    });
    expect(fixationDueText({ kind: "date", on: "2026-06-30" })).toBe("que vence em 30/06/2026");
  });

  it("writes one day in the singular", () => {
    expect(fixationDueText(fixationDue({ modality: "on_fixation", days: 1, dueOn: null }, "2026-03-10"))).toBe(
      "que vence 1 dia depois da fixação (11/03/2026)",
    );
  });
});
