import { configure, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { OptionCombobox, normalizeSearch } from "@/components/shared/option-combobox";

import { optionCountText } from "../lib/labels";
import { balanceQuery, harvestApiParams, ownerApiParams } from "../lib/stock-params";
import { MovementBadges, MovementKindBadge } from "./movement-kind-badge";
import { originHref } from "./origin-text";

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const OPTIONS = [
  { value: "grain", label: "Grãos" },
  { value: "fuel", label: "Combustíveis" },
  { value: "agrochemical", label: "Defensivos agrícolas" },
];

function Harness({ initial = null }: { initial?: string | null }) {
  const [value, setValue] = useState<string | null>(initial);
  return (
    <OptionCombobox
      variant="filter"
      label="Categoria"
      allLabel="Todas"
      allOptionLabel="Todas as categorias"
      placeholder="Escolha a categoria"
      searchLabel="Buscar categoria"
      emptyText="Nenhuma categoria encontrada."
      countText={optionCountText("categoria", "categorias")}
      options={OPTIONS}
      value={value}
      onChange={setValue}
    />
  );
}

describe("the category filter on the shared OptionCombobox", () => {
  it("searches the bundled list without accents or case and chooses", async () => {
    render(<Harness />);

    await userEvent.click(screen.getByRole("combobox", { name: "Categoria: Todas" }));
    await userEvent.type(screen.getByRole("combobox", { name: "Buscar categoria" }), "agricolas");

    await waitFor(() => expect(screen.queryByRole("option", { name: "Grãos" })).toBeNull());
    expect(screen.getByRole("option", { name: "Defensivos agrícolas" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("option", { name: "Defensivos agrícolas" }));
    expect(screen.getByRole("combobox", { name: "Categoria: Defensivos agrícolas" })).toBeInTheDocument();
  });

  it("goes back to all and shows an unknown code as the code", async () => {
    render(<Harness initial="seeds_v2" />);

    const trigger = screen.getByRole("combobox", { name: "Categoria: seeds_v2" });
    await userEvent.click(trigger);
    await userEvent.click(await screen.findByRole("option", { name: "Todas as categorias" }));

    expect(screen.getByRole("combobox", { name: "Categoria: Todas" })).toBeInTheDocument();
  });

  it("says when nothing matches", async () => {
    render(<Harness />);

    await userEvent.click(screen.getByRole("combobox", { name: "Categoria: Todas" }));
    await userEvent.type(screen.getByRole("combobox", { name: "Buscar categoria" }), "xyz");

    expect(await screen.findByText("Nenhuma categoria encontrada.")).toBeInTheDocument();
    expect(normalizeSearch(" Ração ")).toBe("racao");
    expect(optionCountText("tipo", "tipos")(1)).toBe("1 tipo");
    expect(optionCountText("tipo", "tipos")(1200)).toBe("1.200 tipos");
  });
});

describe("movement badges", () => {
  it.each([
    ["entry", "Entrada"],
    ["exit", "Saída"],
    ["transfer", "Transferência"],
    ["adjustment", "Ajuste"],
    ["loss", "Perda"],
    ["reversal", "Estorno"],
  ] as const)("names %s with a word and an icon", (kind, label) => {
    const { container } = render(<MovementKindBadge kind={kind} />);

    expect(screen.getByText(label)).toBeInTheDocument();
    expect(container.querySelector("svg[aria-hidden=true]")).not.toBeNull();
  });

  it("adds Estornado to a reversed movement", () => {
    render(<MovementBadges kind="transfer" reversed />);

    expect(screen.getByText("Transferência")).toBeInTheDocument();
    expect(screen.getByText("Estornado")).toBeInTheDocument();
  });
});

describe("stock params", () => {
  it("sends one parameter or the other for the owner and the harvest", () => {
    expect(ownerApiParams("companhia")).toEqual({ company_stock: true });
    expect(ownerApiParams("p1")).toEqual({ owner_id: "p1" });
    expect(ownerApiParams(null)).toEqual({});
    expect(harvestApiParams("sem-safra")).toEqual({ without_harvest: true });
    expect(harvestApiParams("h1")).toEqual({ harvest_id: "h1" });
  });

  it("builds the query of a balance, with the harvest only for grain", () => {
    expect(balanceQuery({ product_id: "d1", owner_id: null, harvest_id: null, category: "fuel" })).toBe(
      "produto=d1&dono=companhia&safra=todas",
    );
    expect(balanceQuery({ product_id: "p1", owner_id: "o1", harvest_id: null, category: "grain" })).toBe(
      "produto=p1&dono=o1&safra=sem-safra",
    );
  });

  it("links an origin only with its permission", () => {
    const all = { ticket: true, purchase: true, inputPurchase: true, harvestClosing: true };
    const none = { ticket: false, purchase: false, inputPurchase: false, harvestClosing: false };
    expect(originHref({ origin: "ticket", origin_id: "t1" }, all)).toBe("/balanca/tickets/t1");
    expect(originHref({ origin: "ticket_residue", origin_id: "t1" }, all)).toBe("/balanca/tickets/t1");
    expect(originHref({ origin: "ticket_residue", origin_id: "t1" }, none)).toBeNull();
    expect(originHref({ origin: "purchase", origin_id: "c1" }, all)).toBe("/comercial/compras/c1");
    expect(originHref({ origin: "input_purchase", origin_id: "i1" }, all)).toBe(
      "/financeiro/compras-de-insumos/i1",
    );
    expect(originHref({ origin: "harvest_closing", origin_id: "f1" }, all)).toBe("/comercial/fechamentos-de-safra/f1");
    expect(originHref({ origin: "harvest_closing", origin_id: "f1" }, none)).toBeNull();
    expect(originHref({ origin: "ticket", origin_id: "t1" }, none)).toBeNull();
    expect(originHref({ origin: "manual", origin_id: null }, all)).toBeNull();
  });
});

