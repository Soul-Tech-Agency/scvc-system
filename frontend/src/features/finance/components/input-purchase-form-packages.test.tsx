import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aPartner, aProduct } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { PARTNER_ID, aCategory, anAccount, anInputPurchase } from "../test/factories";
import { renderPage, serveAccounts, serveCategories, servePartners, serveProducts } from "../test/helpers";
import { InputPurchaseFormPage } from "./input-purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 40_000 });
configure({ asyncUtilTimeout: 5_000 });

const CLEARED = "Quantidade apagada. Digite de novo.";
const WHOLE = "Use um número inteiro.";
const PACKAGES = /^Embalagens de/;
const STATUS = { selector: "[role=status]" };

const seed = aProduct({ id: "seed", name: "Semente Exemplo", category: "seed", package_grams: 20_000 });
const same = aProduct({ id: "same", name: "Semente Igual", category: "seed", package_grams: 20_000 });
const bigger = aProduct({ id: "bigger", name: "Semente Maior", category: "seed", package_grams: 25_000 });
const loose = aProduct({ id: "loose", name: "Semente Solta", category: "seed", package_grams: null });
const diesel = aProduct({ id: "diesel", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });

function setup() {
  servePartners([aPartner({ id: PARTNER_ID, name: "Posto Boa Estrada", types: ["supplier"] })]);
  serveProducts([seed, same, bigger, loose, diesel]);
  serveCategories([aCategory({ name: "Sementes" })]);
  serveAccounts([anAccount()]);
  const bodies: { items: unknown }[] = [];
  server.use(
    http.post("/input-purchases", async ({ request, response }) => {
      bodies.push((await request.json()) as { items: unknown });
      return response(201).json({ data: anInputPurchase() });
    }),
  );
  renderPage(<InputPurchaseFormPage />);
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

function product(name: string) {
  return choose("Produto do item 1", name);
}

const kilos = () => screen.getByRole("textbox", { name: "Quantidade do item 1" });
const packages = () => screen.getByRole("textbox", { name: PACKAGES });
const cost = () => screen.getByRole("textbox", { name: "Custo total do item 1" });

describe("InputPurchaseFormPage: a seed typed by the package", () => {
  beforeEach(() => resetNavigation());

  it("turns the packages into kilos, shows the price of each, and sends only the kilos (AC-43)", async () => {
    const bodies = setup();
    expect(screen.queryByRole("textbox", { name: PACKAGES })).not.toBeInTheDocument();
    await product("Semente Exemplo");
    expect(screen.getByRole("textbox", { name: /^Embalagens de 20\skg do item 1 \(opcional\)$/ })).toHaveValue("");
    await userEvent.type(packages(), "40");
    expect(kilos()).toHaveValue("800");
    expect(await screen.findByText("Item 1: 800 kg", STATUS)).toBeInTheDocument();
    await userEvent.type(cost(), "440000");
    expect(kilos()).toHaveAccessibleDescription(/^R\$\s5,50 \/ kg$/);
    expect(packages()).toHaveAccessibleDescription(/^R\$\s110,00 por embalagem$/);
    expect(await seriousAxeViolations()).toEqual([]);

    await choose("Fornecedor", "Posto Boa Estrada");
    await choose("Categoria", "Sementes");
    await userEvent.click(screen.getByRole("button", { name: "Registrar compra de insumos" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]!.items).toEqual([{ product_id: "seed", quantity: 800_000, cost: 440_000 }]);
  });

  it("counts the packages of the kilos that were typed, only when they are whole (AC-43, AC-44)", async () => {
    setup();
    await product("Semente Exemplo");
    await userEvent.type(cost(), "440000");
    await userEvent.type(kilos(), "800");
    expect(packages()).toHaveValue("40");
    await userEvent.clear(kilos());
    await userEvent.type(kilos(), "310");
    expect(packages()).toHaveValue("");
    expect(screen.queryByText(/por embalagem$/)).not.toBeInTheDocument();
    expect(screen.getByText(/ \/ kg$/)).toBeInTheDocument();
  });

  it("clears the kilos with the packages, and shows today's messages under the kilos", async () => {
    setup();
    await product("Semente Exemplo");
    await userEvent.type(packages(), "0");
    await waitFor(() => expect(kilos()).toHaveAccessibleDescription("A quantidade deve ser maior que zero."));
    await userEvent.clear(packages());
    expect(kilos()).toHaveValue("");
    await userEvent.tab();
    await waitFor(() => expect(kilos()).toHaveAccessibleDescription("Informe a quantidade."));
    await userEvent.type(packages(), "2");
    await waitFor(() => expect(kilos()).toBeValid());
    expect(kilos()).toHaveValue("40");
  });

  it("refuses half a package while it is typed, and takes the number once it is whole", async () => {
    setup();
    await product("Semente Exemplo");
    await userEvent.type(packages(), "2,5");
    expect(packages()).toHaveValue("2,5");
    expect(packages()).toBeInvalid();
    expect(packages()).toHaveAccessibleDescription(WHOLE);
    expect(kilos()).toHaveValue("");
    expect(kilos()).toBeValid();
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.keyboard("{Backspace}{Backspace}");
    expect(packages()).toHaveValue("2");
    expect(packages()).toBeValid();
    expect(kilos()).toHaveValue("40");
  });

  it.each(["40,0", "1.5"])("refuses %s pasted as packages, until the kilos are typed", async (text) => {
    setup();
    await product("Semente Exemplo");
    await userEvent.click(packages());
    await userEvent.paste(text);
    expect(packages()).toHaveValue(text);
    expect(packages()).toHaveAccessibleDescription(WHOLE);
    expect(kilos()).toHaveValue("");
    await userEvent.type(kilos(), "310");
    expect(packages()).toHaveValue("");
    expect(packages()).toBeValid();
  });

  it("says the item, so that the same kilos are heard in two items in a row", async () => {
    setup();
    await product("Semente Exemplo");
    await userEvent.type(packages(), "40");
    expect(await screen.findByText("Item 1: 800 kg", STATUS)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await choose("Produto do item 2", "Semente Igual");
    await userEvent.type(screen.getByRole("textbox", { name: /^Embalagens de 20\skg do item 2/ }), "40");
    expect(await screen.findByText("Item 2: 800 kg", STATUS)).toBeInTheDocument();
  });

  it("asks for nothing on the way between the kilos and the packages", async () => {
    setup();
    await product("Semente Exemplo");
    await userEvent.click(kilos());
    await userEvent.tab();
    expect(packages()).toHaveFocus();
    await userEvent.tab({ shift: true });
    expect(kilos()).toHaveFocus();
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(kilos()).toBeValid();
    await userEvent.tab();
    await userEvent.tab();
    expect(cost()).toHaveFocus();
    await waitFor(() => expect(kilos()).toHaveAccessibleDescription("Informe a quantidade."));
  });

  it.each([
    ["another package", "Semente Maior"],
    ["no package", "Semente Solta"],
    ["another unit", "Diesel S10"],
  ])("clears the kilos that came from packages when the next product has %s, and says so", async (_name, next) => {
    setup();
    await product("Semente Exemplo");
    await userEvent.type(packages(), "40");
    await product(next);
    expect(kilos()).toHaveValue("");
    expect(kilos()).toHaveAccessibleDescription(CLEARED);
    expect(await screen.findByText(`Item 1: ${CLEARED}`, STATUS)).toBeInTheDocument();
    await userEvent.type(kilos(), "5");
    expect(kilos()).not.toHaveAccessibleDescription();
  });

  it("keeps the kilos of the same package, and the ones typed as kilos", async () => {
    setup();
    await product("Semente Exemplo");
    await userEvent.type(packages(), "40");
    await product("Semente Igual");
    expect(kilos()).toHaveValue("800");
    expect(packages()).toHaveValue("40");

    await userEvent.clear(kilos());
    await userEvent.type(kilos(), "750");
    await product("Semente Maior");
    expect(kilos()).toHaveValue("750");
    expect(packages()).toHaveValue("30");
    expect(kilos()).not.toHaveAccessibleDescription();
  });

  it("types a seed without a package by the kilo, as before (AC-45)", async () => {
    setup();
    await product("Semente Solta");
    await userEvent.type(kilos(), "800");
    expect(screen.queryByRole("textbox", { name: PACKAGES })).not.toBeInTheDocument();
  });

  it("takes no packages beyond what a quantity can hold", async () => {
    setup();
    await product("Semente Exemplo");
    await userEvent.type(packages(), "7");
    await userEvent.click(packages());
    await userEvent.paste("99999999999999999999");
    expect(packages()).toHaveValue("7");
    expect(kilos()).toHaveValue("140");
  });
});
