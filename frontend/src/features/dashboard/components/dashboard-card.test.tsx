import { render, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import type { Card, CardValue, Formula } from "../api/types";
import { aCard, aCatalog, aValue, BALANCE, IDS, RECEIVABLE } from "../test/dashboard-factories";
import { DashboardCard } from "./dashboard-card";

const FORMULA: Formula = { op: "div", args: [BALANCE, RECEIVABLE] };
const NOTHING = { value: null, unit: null };

function show(value: Partial<CardValue>, card: Partial<Card> = {}) {
  render(
    <DashboardCard
      card={aCard(1, { title: "Meu número", ...card })}
      value={aValue(value)}
      catalog={aCatalog()}
      canEdit
      onRetry={vi.fn()}
    />,
  );
  return screen.getByRole("region", { name: "Meu número" });
}

describe("DashboardCard", () => {
  it("lists one line for each harvest in progress", () => {
    const formula: Formula = { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current" } };
    const corn = { id: IDS.cornHarvest, name: "Milho 2026/27", crop: "milho" };
    const second = { id: IDS.cornSecond, name: "Milho safrinha 2027", crop: "milho" };
    const region = show(
      {
        ...NOTHING,
        harvests: [corn, second],
        lines: [
          { harvest: corn, value: "1200.00", unit: "sc" },
          { harvest: second, value: "800.00", unit: "sc" },
        ],
      },
      { formula },
    );
    expect(within(region).getAllByRole("listitem").map((item) => item.textContent)).toEqual([
      "Milho 2026/271.200,00\u00a0sc",
      "Milho safrinha 2027800,00\u00a0sc",
    ]);
    expect(region).toHaveTextContent("Do estoque da companhia");
    expect(region).not.toHaveTextContent("Safras usadas");
  });

  it("marks negative money with the sign and the color", () => {
    show({ value: "-41870.30" });
    expect(screen.getByText("−R$ 41.870,30")).toHaveClass("text-destructive");
  });

  it("shows a count as a plain number", () => {
    show({ value: "-3", unit: "count" }, { formula: { metric: "inventory.negative_count" } });
    expect(screen.getByText("−3")).not.toHaveClass("text-destructive");
  });

  it.each<[string, Partial<CardValue>, Partial<Card>, string]>([
    ["no permission", { state: "no_permission" }, {}, "Sem permissão para ver este dado."],
    [
      "no permission in a formula",
      { state: "no_permission" },
      { formula: FORMULA },
      "Sem permissão para ver um dos dados deste card.",
    ],
    ["nothing served", { state: "unavailable", reason: { code: "not_served" } }, {}, "Este dado não está disponível agora."],
    ["not found", { state: "unavailable", reason: { code: "not_found" } }, {}, "Produto ou safra não encontrado."],
    [
      "no board price",
      { state: "unavailable", reason: { code: "no_board_price", product_id: IDS.soy } },
      {},
      "Falta a lousa de Soja.",
    ],
    [
      "no board price of an unknown product",
      { state: "unavailable", reason: { code: "no_board_price", product_id: IDS.gone } },
      {},
      "Falta a lousa de um produto.",
    ],
    [
      "no purchase",
      { state: "unavailable", reason: { code: "no_priced_purchase" } },
      {},
      "Nenhuma compra com preço nesta safra.",
    ],
    [
      "no sale",
      { state: "unavailable", reason: { code: "no_priced_sale" } },
      {},
      "Nenhuma venda com preço nesta safra.",
    ],
    ["no harvest", { state: "no_current_harvest" }, {}, "Nenhuma safra em andamento"],
    ["a failure", { state: "failed" }, {}, "Não foi possível calcular."],
    ["a division by zero", { state: "division_by_zero" }, { formula: FORMULA }, "Divisão por zero."],
    ["an overflow", { state: "too_large" }, { formula: FORMULA }, "Valor grande demais para mostrar."],
  ])("explains %s", (_name, value, card, text) => {
    const region = show({ ...NOTHING, ...value }, card);
    expect(within(region).getByText(text)).toBeInTheDocument();
    const canFix = value.state === "unavailable";
    expect(within(region).queryAllByRole("link", { name: "Editar card" })).toHaveLength(canFix ? 1 : 0);
    const canRetry = value.state === "failed";
    expect(within(region).queryAllByRole("button")).toHaveLength(canRetry ? 1 : 0);
  });

  it("warns about mixed units without hiding the value", () => {
    const region = show(
      { value: "10.00", unit: "none", warnings: [{ code: "mixed_units", units: ["brl", "sc"] }] },
      { formula: FORMULA },
    );
    expect(region).toHaveTextContent("10,00");
    expect(region).toHaveTextContent("Saldo das contas ÷ A receber em aberto");
    expect(region).toHaveTextContent("Atenção: este card combina unidades diferentes (R$ e sc).");
  });

  it("says that the payroll amounts are not in the value", () => {
    const region = show({ value: "10.00", warnings: [{ code: "payroll_hidden", units: [] }] });
    expect(region).toHaveTextContent("10,00");
    expect(region).toHaveTextContent("Sem os gastos com pessoal: você não tem permissão para ver.");
    expect(region).not.toHaveTextContent("unidades diferentes");
  });

  it("says that the contracts by value are not in the sacks", () => {
    const region = show(
      { value: "0.00", unit: "sc", warnings: [{ code: "contracts_by_value_left_out", units: [] }] },
      { formula: { metric: "finance.contracts_to_deliver", params: { product_id: IDS.soy, harvest: IDS.soyPast } } },
    );
    expect(region).toHaveTextContent("0,00");
    expect(region).toHaveTextContent("Sem contar contratos por valor.");
    expect(region).not.toHaveTextContent("Sem os gastos com pessoal");
  });

  it("does not show a number it cannot keep exact", () => {
    expect(show({ value: "90071992547409.92" })).toHaveTextContent(
      /Valor muito grande.*Valor exato: R\$\s90\.071\.992\.547\.409,92\./,
    );
  });
});
