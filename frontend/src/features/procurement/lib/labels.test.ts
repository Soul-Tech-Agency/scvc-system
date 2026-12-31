import { describe, expect, it } from "vitest";

import { PURCHASE_UNITS, quantityText } from "./labels";

const read = (quantity: string, unit: string) => quantityText({ quantity, unit }).replaceAll("\u00a0", " ");

describe("quantityText", () => {
  it("writes every unit in the singular for one and in the plural for two", () => {
    expect(PURCHASE_UNITS.map(({ value }) => `${read("1", value)}, ${read("2", value)}`)).toEqual([
      "1 unidade, 2 unidades",
      "1 peça, 2 peças",
      "1 par, 2 pares",
      "1 jogo, 2 jogos",
      "1 caixa, 2 caixas",
      "1 pacote, 2 pacotes",
      "1 fardo, 2 fardos",
      "1 saco, 2 sacos",
      "1 rolo, 2 rolos",
      "1 barra, 2 barras",
      "1 lata, 2 latas",
      "1 galão, 2 galões",
      "1 balde, 2 baldes",
      "1 metro linear, 2 metros lineares",
      "1 m², 2 m²",
      "1 m³, 2 m³",
      "1 litro, 2 litros",
      "1 quilo, 2 quilos",
      "1 tonelada, 2 toneladas",
      "1 hora, 2 horas",
      "1 diária, 2 diárias",
      "1 serviço, 2 serviços",
    ]);
  });

  it("keeps the singular up to two, and the name of a unit it does not know", () => {
    expect(read("0.5", "liter")).toBe("0,5 litro");
    expect(read("1.5", "liter")).toBe("1,5 litro");
    expect(read("2.5", "liter")).toBe("2,5 litros");
    expect(read("3", "future_unit")).toBe("3 future_unit");
  });
});
