import { describe, expect, it } from "vitest";

import {
  commissionCountText,
  commissionSentence,
  deliveryCommissionText,
  rateShort,
  rateTerms,
  rateText,
} from "./brokerage";
import {
  LAUDO_SUGGESTIONS,
  qualityItemCountText,
  qualityItemText,
  qualitySummary,
  sameItemName,
} from "./quality";
import { brokerageCommissionsPath, contractCommissionsPath, originPath, qualityStandardPath } from "./paths";
import { generatedTitleHint, titleOriginLabel } from "./labels";

function plain(text: string): string {
  return text.replace(/ /g, " ");
}

describe("brokerage texts", () => {
  it("reads a rate of each kind", () => {
    expect(rateTerms({ kind: "per_sack", value: 10 })).toEqual({ kind: "per_sack", cents: 10 });
    expect(rateTerms({ kind: "fixed", value: "50000" })).toEqual({ kind: "fixed", cents: 50_000 });
    expect(rateTerms({ kind: "percentage", value: "0.5" })).toEqual({ kind: "percentage", percent: "0.5" });
    expect(rateTerms({ kind: "other", value: 1 })).toBeNull();
  });

  it("tells the commission in words and in short", () => {
    expect(plain(rateText({ kind: "per_sack", value: 10 }, "sale"))).toBe("R$ 0,10 por saca de cada venda");
    expect(rateText({ kind: "percentage", value: "0.50" }, "purchase")).toBe("0,50% do valor de cada compra");
    expect(plain(rateText({ kind: "fixed", value: 50_000 }, "sale"))).toBe("R$ 500,00 por este contrato");
    expect(plain(rateShort({ kind: "per_sack", value: 10 }))).toBe("R$ 0,10 / sc");
    expect(rateShort({ kind: "percentage", value: "0.5" })).toBe("0,50%");
    expect(rateShort({ kind: "fixed", value: 50_000 })).toBe("Valor fixo");
  });

  it("builds the sentence of the commission with or without a date", () => {
    expect(
      plain(
        commissionSentence({
          broker: "Vinicius",
          terms: { kind: "per_sack", cents: 10 },
          contractKind: "sale",
          dueOn: "2026-06-30",
        }),
      ),
    ).toBe("O corretor Vinicius ganha R$ 0,10 por saca de cada venda. A companhia paga em 30/06/2026.");
    expect(
      commissionSentence({ broker: "Vinicius", terms: { kind: "percentage", percent: "0.50" }, contractKind: "purchase", dueOn: null }),
    ).toBe(
      "O corretor Vinicius ganha 0,50% do valor de cada compra. Ainda não há data de pagamento: as comissões ficam a pagar, sem data.",
    );
    expect(
      plain(commissionSentence({ broker: "Vinicius", terms: { kind: "fixed", cents: 50_000 }, contractKind: "sale", dueOn: null })),
    ).toBe(
      "O corretor Vinicius ganha R$ 500,00 por este contrato. Ainda não há data de pagamento: a comissão fica a pagar, sem data.",
    );
  });

  it("tells a delivery's commission and counts them", () => {
    expect(plain(deliveryCommissionText({ value: 5_000, status: "earned" }))).toBe("R$ 50,00 · Ganha");
    expect(deliveryCommissionText({ value: null, status: "pending" })).toBe("Aguardando o preço");
    expect(commissionCountText(1)).toBe("1 comissão");
    expect(commissionCountText(7)).toBe("7 comissões");
  });

  it("links a broker's conta to its commissions", () => {
    expect(contractCommissionsPath("c")).toBe("/financeiro/comissoes?contrato=c&periodo=todos");
    expect(brokerageCommissionsPath("b")).toBe("/financeiro/comissoes?corretagem=b&periodo=todos");
    expect(originPath("brokerage", "b")).toBe("/financeiro/comissoes?corretagem=b&periodo=todos");
    expect(titleOriginLabel("brokerage")).toBe("Comissão de corretagem");
    expect(generatedTitleHint("brokerage")).toBe("Vem das comissões do corretor.");
    expect(generatedTitleHint("brokerage", { full: true })).toBe(
      "Vem das comissões do corretor: sai quando o corretor ou as entregas saírem do contrato.",
    );
  });
});

describe("quality texts", () => {
  const items = [
    { name: "Umidade", limit: { kind: "maximum", value: "14", unit: "percent", allowed: null, text: null } },
    { name: "Temperatura", limit: { kind: "maximum", value: "40.5", unit: "celsius", allowed: null, text: null } },
    { name: "Insetos vivos", limit: { kind: "yes_no", value: null, unit: null, allowed: false, text: null } },
    { name: "Tipo de produto", limit: { kind: "text", value: null, unit: null, allowed: null, text: "Declarado Intacta" } },
  ];

  it("writes a limit as the screens read it", () => {
    expect(items.map(qualityItemText)).toEqual([
      "Umidade: até 14,00 %",
      "Temperatura: até 40,50 °C",
      "Insetos vivos: não permitido",
      "Tipo de produto: Declarado Intacta",
    ]);
    expect(qualitySummary(items)).toBe(
      "Umidade: até 14,00 %; Temperatura: até 40,50 °C; Insetos vivos: não permitido; +1",
    );
    expect(qualityItemCountText(1)).toBe("1 item");
    expect(qualityItemCountText(5)).toBe("5 itens");
    expect(qualityStandardPath("p")).toBe("/comercial/padroes-de-classificacao/p");
  });

  it("compares names ignoring case and spaces, and suggests the laudo's items", () => {
    expect(sameItemName(" umidade ", "Umidade")).toBe(true);
    expect(sameItemName("Umidade", "Umidades")).toBe(false);
    expect(LAUDO_SUGGESTIONS.find((each) => each.label === "Declarado Intacta (soja)")).toMatchObject({
      name: "Tipo de produto",
      kind: "text",
      text: "Declarado Intacta",
    });
    expect(LAUDO_SUGGESTIONS.find((each) => each.label === "Temperatura")).toMatchObject({ unit: "celsius" });
    expect(LAUDO_SUGGESTIONS).toHaveLength(16);
  });
});
