import { describe, expect, it } from "vitest";

import { aGrainLine, aPaidBill, aPosition, aPositionWithAdvances, aPositionWithReturns } from "../test/shareholder";
import { csvMoney, csvSacks, csvText, positionCsv, positionCsvFileName } from "./shareholder-csv";

describe("the position CSV (AC-29a)", () => {
  it("starts with a BOM, uses ; and CRLF, and the agreed header", () => {
    const text = positionCsv(aPosition());
    expect(text.startsWith("﻿")).toBe(true);
    const lines = text.slice(1).split("\r\n");
    expect(lines[0]).toBe("Bloco;Linha;Detalhe;Data;Quantidade (sc);Valor (R$)");
    expect(lines.at(-1)).toBe("");
    expect(text.slice(1).replaceAll("\r\n", "")).not.toContain("\n");
  });

  it("writes numbers with a decimal comma, no thousands separator and no R$", () => {
    expect(csvMoney(15248550)).toBe("152485,50");
    expect(csvMoney(5)).toBe("0,05");
    expect(csvMoney(null)).toBe("");
    expect(csvSacks(194059800)).toBe("3234,33");
  });

  it("protects text cells against formula injection and quotes separators", () => {
    expect(csvText("=SUM(A1)")).toBe("'=SUM(A1)");
    expect(csvText("+1")).toBe("'+1");
    expect(csvText("-1")).toBe("'-1");
    expect(csvText("@x")).toBe("'@x");
    expect(csvText("\tx")).toBe("'\tx");
    expect(csvText('a;b "c"')).toBe('"a;b ""c"""');
    const text = positionCsv(aPosition({
      shareholder_owes: {
        ...aPosition().shareholder_owes,
        paid_bills: { total: 1, truncated: false, items: [aPaidBill({ description: "=HYPERLINK(\"x\")" })] },
      },
    }));
    expect(text).toContain(`"'=HYPERLINK(""x"")"`);
  });

  it("lists every block in order, the purchase split, the grain and the net in words", () => {
    const lines = positionCsv(aPosition()).slice(1).split("\r\n");
    expect(lines[1]).toBe("Posição do sócio;Magno Antônio Moreira Lemos;;11/12/2026;;");
    expect(lines[2]).toBe("A Cerealista deve ao sócio;Compra de milho 16/09/2026;Compra de grão;30/09/2026;;150000,00");
    expect(lines[3]).toBe("A Cerealista deve ao sócio;Compra de milho 16/09/2026;Bruto;16/09/2026;;152485,50");
    expect(lines[4]).toBe("A Cerealista deve ao sócio;Compra de milho 16/09/2026;Retido;16/09/2026;;2485,50");
    expect(lines[5]).toBe("A Cerealista deve ao sócio;Compra de milho 16/09/2026;Líquido;16/09/2026;;150000,00");
    expect(lines[6]).toBe("Contas pagas pela Cerealista em nome do sócio;Energia fazenda;Copel;10/08/2026;;40000,00");
    expect(lines[7]).toContain("Grão devido;Milho safrinha 2026;Valor de referência (R$");
    expect(lines[7]).toMatch(/;3234,33;194059,80$/);
    expect(lines[8]).toBe("A Cerealista deve ao sócio;Total;;;;150000,00");
    expect(lines[9]).toBe("O sócio deve à Cerealista;Total;;;;234059,80");
    expect(lines[10]).toBe("Saldo após o encontro;A favor da Cerealista;;;;84059,80");
    expect(lines[11]).toBe("Posição para conferência: nada foi lançado.;;;;;");
  });

  it("lists his farms before the totals, outside them, and names nobody else's farm", () => {
    const plain = positionCsv(aPosition()).split("\r\n");
    const lines = positionCsv(
      aPosition({
        farm_debts: [{ farm_name: "=Fazenda Exemplo", open_amount: 1250000 }],
        farms_not_linked: [{ farm_name: "Sítio Exemplo", reason: "other_cpf" }],
      }),
    ).split("\r\n");

    expect(lines[8]).toBe("Fazendas do sócio (fora do total);'=Fazenda Exemplo;Fora do total;;;12500,00");
    expect(lines.join("\n")).not.toContain("Sítio Exemplo");
    expect([...lines.slice(0, 8), ...lines.slice(9)]).toEqual(plain);
  });

  it("says when a grain line has no price and when a list was cut", () => {
    const base = aPosition();
    const text = positionCsv(
      aPosition({
        company_owes: { ...base.company_owes, open_payables_truncated: true },
        shareholder_owes: {
          ...base.shareholder_owes,
          grain_debts: {
            total_value: 0,
            truncated: false,
            items: [aGrainLine({ reference_price: null, reference_value: null })],
          },
        },
        net: { amount: 8405980, grain_value_missing: true },
      }),
    );
    expect(text).toContain("Grão devido;Milho safrinha 2026;Sem preço de referência;;3234,33;");
    expect(text).toContain('A Cerealista deve ao sócio;"Lista cortada em 500 linhas; os totais contam todas."');
    expect(text).toContain("Saldo sem o valor do grão;A favor de Magno Antônio Moreira Lemos;;;;84059,80");
  });

  it("gives each contract's advance a row, so the rows add up to the total", () => {
    const position = aPositionWithAdvances();
    const advances = position.shareholder_owes.advances;
    if (advances) advances.truncated = true;
    const lines = positionCsv(position).split("\r\n");
    const first = lines.indexOf("Adiantamentos a abater;Compra 012/2027 (aberto);;;;20000,00");
    expect(lines[first - 1]).toMatch(/^Grão devido;/);
    expect(lines.slice(first + 1, first + 3)).toEqual([
      "Adiantamentos a abater;Compra 009/2027 (encerrado);;;;5000,00",
      'Adiantamentos a abater;"Lista cortada em 500 linhas; os totais contam todas.";;;;',
    ]);
    expect(positionCsv(aPosition())).not.toContain("Adiantamentos a abater");
  });

  it("lists the money to return on each side, only when there is some", () => {
    const lines = positionCsv(aPositionWithReturns()).split("\r\n");
    const toHim = lines.indexOf("Dinheiro a devolver ao sócio;Venda de milho;Último pagamento;20/11/2026;;400,00");
    const fromHim = lines.indexOf(
      "Dinheiro que o sócio tem a devolver;Compra de soja;Último pagamento;20/11/2026;;600,00",
    );
    expect(lines[toHim - 1]).toMatch(/^A Cerealista deve ao sócio;/);
    expect(lines[fromHim - 1]).toMatch(/^Grão devido;/);
    expect(lines).toContain("A Cerealista deve ao sócio;Total;;;;150400,00");
    expect(lines).toContain("O sócio deve à Cerealista;Total;;;;234659,80");
    expect(positionCsv(aPosition())).not.toContain("Dinheiro");
  });

  it("names the file after the sócio and the date", () => {
    expect(positionCsvFileName(aPosition())).toBe("posicao-magno-antonio-moreira-lemos-2026-12-11.csv");
  });

  it("protects cells whose formula starts after spaces or with full-width signs", () => {
    expect(csvText(" =1+1")).toBe("' =1+1");
    expect(csvText("\u00a0\u00a0+1")).toBe("'\u00a0\u00a0+1");
    expect(csvText("\uff1dSUM(A1)")).toBe("'\uff1dSUM(A1)");
    expect(csvText("\uff0b1")).toBe("'\uff0b1");
    expect(csvText("\uff0d1")).toBe("'\uff0d1");
    expect(csvText("\uff20x")).toBe("'\uff20x");
    expect(csvText("Energia fazenda")).toBe("Energia fazenda");
    expect(csvText("Conta 2-1")).toBe("Conta 2-1");
  });
});
