import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  CONTRACT_ID,
  SALE_CONTRACT_ID,
  SOY_ID,
  aContract,
  aQualityItem,
  aQualityStandard,
  aSaleContract,
  sacks,
} from "../test/factories";
import {
  STEP_NAMES,
  continueTo,
  fillAbout,
  fillFixedPrice,
  setupContractForm,
} from "../test/contract-form";
import { renderPage, serveContract, serveProducts, serveQualityStandards } from "../test/helpers";
import { ContractCreatePage, ContractEditPage } from "./contract-form";
import { QualityStandardEditPage, QualityStandardNewPage } from "./quality-standard-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

beforeEach(() => resetNavigation());

function servePatch() {
  const bodies: { productId: string; body: unknown }[] = [];
  server.use(
    http.patch("/quality-standards/{product_id}", async ({ params, request, response }) => {
      bodies.push({ productId: String(params.product_id), body: await request.json() });
      return response(200).json({ data: aQualityStandard({ product_id: SOY_ID }) });
    }),
  );
  return bodies;
}

async function addItem(name: string) {
  const before = screen.queryAllByRole("textbox", { name: /^Nome do item/ }).length;
  await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
  const field = await screen.findByRole("textbox", { name: `Nome do item ${before + 1}` });
  await userEvent.type(field, name);
  return before + 1;
}

async function pick(label: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: label }));
  await userEvent.click(await screen.findByRole("option", { name: option }));
}

describe("Defining a standard from scratch (AC-1)", () => {
  it("saves the five items of the soybean standard as the criterion has them, in order", async () => {
    const success = vi.spyOn(notify, "success");
    serveQualityStandards([]);
    serveProducts([aProduct({ id: SOY_ID, name: "Soja" })]);
    const bodies = servePatch();
    renderPage(<QualityStandardNewPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Soja/ }));

    const first = await addItem("Umidade");
    await userEvent.type(screen.getByRole("textbox", { name: `Limite do item ${first}` }), "14");
    const second = await addItem("Matérias estranhas e impurezas");
    await userEvent.type(screen.getByRole("textbox", { name: `Limite do item ${second}` }), "0");
    const third = await addItem("Ardidos e avariados (total)");
    await userEvent.type(screen.getByRole("textbox", { name: `Limite do item ${third}` }), "8");
    const fourth = await addItem("Insetos vivos");
    await pick(`Tipo de limite do item ${fourth}`, "Sim ou não");
    await pick(`Permitido no item ${fourth}`, "Não");
    const fifth = await addItem("Tipo de produto");
    await pick(`Tipo de limite do item ${fifth}`, "Texto");
    await userEvent.type(screen.getByRole("textbox", { name: `Texto do item ${fifth}` }), "Declarado Intacta");

    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      productId: SOY_ID,
      body: {
        items: [
          { name: "Umidade", limit: { kind: "maximum", value: "14.00", unit: "percent" } },
          { name: "Matérias estranhas e impurezas", limit: { kind: "maximum", value: "0.00", unit: "percent" } },
          { name: "Ardidos e avariados (total)", limit: { kind: "maximum", value: "8.00", unit: "percent" } },
          { name: "Insetos vivos", limit: { kind: "yes_no", allowed: false } },
          { name: "Tipo de produto", limit: { kind: "text", text: "Declarado Intacta" } },
        ],
      },
    });
    expect(success).toHaveBeenCalledWith("Padrão salvo.");
    expect(router.push).toHaveBeenCalledWith("/comercial/padroes-de-classificacao");
  });

  it("sends the unit of a temperature and of a count, and keeps a decimal comma out of the body", async () => {
    serveQualityStandards([]);
    serveProducts([aProduct({ id: SOY_ID, name: "Soja" })]);
    const bodies = servePatch();
    renderPage(<QualityStandardNewPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Soja/ }));
    const first = await addItem("Temperatura");
    await pick(`Unidade do item ${first}`, "°C");
    await userEvent.type(screen.getByRole("textbox", { name: `Limite do item ${first}` }), "40,5");
    const second = await addItem("Sementes tóxicas (quantidade)");
    await pick(`Unidade do item ${second}`, "unidades");
    await userEvent.type(screen.getByRole("textbox", { name: `Limite do item ${second}` }), "3");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.body).toEqual({
      items: [
        { name: "Temperatura", limit: { kind: "maximum", value: "40.50", unit: "celsius" } },
        { name: "Sementes tóxicas (quantidade)", limit: { kind: "maximum", value: "3.00", unit: "units" } },
      ],
    });
  });
});

describe("The rules of an item (AC-8)", () => {
  async function openNew() {
    serveQualityStandards([]);
    serveProducts([aProduct({ id: SOY_ID, name: "Soja" })]);
    const bodies = servePatch();
    renderPage(<QualityStandardNewPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Soja/ }));
    return bodies;
  }

  it("asks the name, the limit, the permission, and the text of each row, and sends nothing", async () => {
    const bodies = await openNew();
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome do item 2" }), "Insetos vivos");
    await pick("Tipo de limite do item 2", "Sim ou não");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome do item 3" }), "Tipo de produto");
    await pick("Tipo de limite do item 3", "Texto");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));

    expect(await screen.findByText("Informe o nome do item.")).toBeInTheDocument();
    expect(screen.getByText("Informe o limite.")).toBeInTheDocument();
    expect(screen.getByText("Escolha se é permitido ou não.")).toBeInTheDocument();
    expect(screen.getByText("Informe o texto.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome do item 1" })).toHaveFocus());
    expect(bodies).toEqual([]);
  });

  it("refuses a repeated name ignoring case and spaces, on the second row", async () => {
    const bodies = await openNew();
    const first = await addItem("Umidade");
    await userEvent.type(screen.getByRole("textbox", { name: `Limite do item ${first}` }), "14");
    const second = await addItem("  umidade ");
    await userEvent.type(screen.getByRole("textbox", { name: `Limite do item ${second}` }), "13");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    const message = await screen.findByText("Este item já está no padrão.");
    expect(screen.getByRole("textbox", { name: "Nome do item 2" })).toHaveAccessibleDescription(
      expect.stringContaining("Este item já está no padrão."),
    );
    expect(message).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("refuses a percentage above 100 and more than 2 decimal places, and accepts exactly 100 and 2 places", async () => {
    const bodies = await openNew();
    const first = await addItem("Umidade");
    const limit = screen.getByRole("textbox", { name: `Limite do item ${first}` });
    await userEvent.type(limit, "100,01");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(await screen.findByText("O percentual não pode passar de 100.")).toBeInTheDocument();
    await userEvent.clear(limit);
    await userEvent.type(limit, "1,234");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(await screen.findByText("Use até 2 casas decimais.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
    await userEvent.clear(limit);
    await userEvent.type(limit, "100");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.body).toEqual({ items: [{ name: "Umidade", limit: { kind: "maximum", value: "100.00", unit: "percent" } }] });
  });

  it("does not limit a temperature to 100, and lets the API refuse a value of 100.000 or more under the list", async () => {
    const bodies = await openNew();
    server.use(
      http.patch("/quality-standards/{product_id}", ({ response }) =>
        response(422).json(errorBody("invalid", "O valor máximo deve ser menor que 100.000.", "items")),
      ),
    );
    const first = await addItem("Temperatura");
    await pick(`Unidade do item ${first}`, "°C");
    await userEvent.type(screen.getByRole("textbox", { name: `Limite do item ${first}` }), "100000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(await screen.findByText("O valor máximo deve ser menor que 100.000.")).toBeInTheDocument();
    expect(screen.queryByText("O percentual não pode passar de 100.")).not.toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("keeps only the numbers and one separator in a limit", async () => {
    await openNew();
    const first = await addItem("Umidade");
    const limit = screen.getByRole("textbox", { name: `Limite do item ${first}` });
    await userEvent.type(limit, "-1a4.5,6");
    expect(limit).toHaveValue("14,56");
  });

  it("clears the limit when the kind changes, and says so", async () => {
    await openNew();
    const first = await addItem("Umidade");
    await userEvent.type(screen.getByRole("textbox", { name: `Limite do item ${first}` }), "14");
    await pick(`Tipo de limite do item ${first}`, "Texto");
    expect(await screen.findByText("Limite limpo: o tipo mudou.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: `Texto do item ${first}` })).toHaveValue("");
    await pick(`Tipo de limite do item ${first}`, "Máximo");
    expect(screen.getByRole("textbox", { name: `Limite do item ${first}` })).toHaveValue("");
    expect(screen.getByRole("combobox", { name: `Unidade do item ${first}` })).toHaveTextContent("%");
  });

  it("stops at 50 items and says so, also for the laudo", async () => {
    serveQualityStandards([
      aQualityStandard({
        product_id: SOY_ID,
        items: Array.from({ length: 50 }, (_, index) => aQualityItem({ position: index + 1, name: `Item ${index + 1}` })),
      }),
    ]);
    renderPage(<QualityStandardEditPage productId={SOY_ID} />);
    await screen.findByRole("textbox", { name: "Nome do item 50" });
    expect(screen.getByRole("button", { name: "Adicionar item" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Adicionar do laudo" })).toBeDisabled();
    expect(screen.getByText("No máximo 50 itens.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover o item 50" }));
    expect(screen.getByRole("button", { name: "Adicionar item" })).toBeEnabled();
    expect(screen.queryByText("No máximo 50 itens.")).not.toBeInTheDocument();
  });
});

describe("Leaving, refusing a second standard, and removing", () => {
  it("asks before discarding what was typed, and goes back when the person agrees", async () => {
    serveQualityStandards([]);
    serveProducts([aProduct({ id: SOY_ID, name: "Soja" })]);
    renderPage(<QualityStandardNewPage />);
    await userEvent.click(await screen.findByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith("/comercial/padroes-de-classificacao");

    router.push.mockClear();
    await addItem("Umidade");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    expect(router.push).toHaveBeenCalledWith("/comercial/padroes-de-classificacao");
  });

  it("refuses to define a product that already has a standard and does not call the API", async () => {
    serveQualityStandards([aQualityStandard({ product_id: SOY_ID })]);
    serveProducts([aProduct({ id: SOY_ID, name: "Soja" })]);
    const bodies = servePatch();
    renderPage(<QualityStandardNewPage />);
    await userEvent.click(await screen.findByRole("combobox", { name: "Produto" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Soja/ }));
    await addItem("Umidade");
    await userEvent.type(screen.getByRole("textbox", { name: "Limite do item 1" }), "14");
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(await screen.findByText("Este produto já tem padrão.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Abrir o padrão" })).toHaveAttribute(
      "href",
      `/comercial/padroes-de-classificacao/${SOY_ID}`,
    );
    expect(bodies).toEqual([]);
  });

  it("removes the standard from its page, after confirming, and goes back to the list", async () => {
    const success = vi.spyOn(notify, "success");
    serveQualityStandards([aQualityStandard({ product_id: SOY_ID })]);
    const bodies = servePatch();
    renderPage(<QualityStandardEditPage productId={SOY_ID} />);
    expect(await screen.findByRole("heading", { level: 1, name: "Padrão de classificação de Soja" })).toBeInTheDocument();
    expect(screen.getByText("O produto não muda.")).toBeInTheDocument();
    expect(
      screen.getByText("Mudar o padrão vale para os contratos de venda novos. Os contratos que já existem mantêm os itens deles."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover o padrão" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover o padrão de classificação de Soja?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover padrão" }));
    await waitFor(() => expect(bodies).toEqual([{ productId: SOY_ID, body: { items: [] } }]));
    expect(success).toHaveBeenCalledWith("Padrão removido.");
    expect(router.push).toHaveBeenCalledWith("/comercial/padroes-de-classificacao");
  });

  it("does not let the list be saved empty from the edit page", async () => {
    serveQualityStandards([aQualityStandard({ product_id: SOY_ID })]);
    const bodies = servePatch();
    renderPage(<QualityStandardEditPage productId={SOY_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Remover o item 2" }));
    await userEvent.click(screen.getByRole("button", { name: "Remover o item 1" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar padrão" }));
    expect(await screen.findByText("Adicione pelo menos um item.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("says a member cannot see the products and keeps the button off", async () => {
    serveQualityStandards([]);
    renderPage(<QualityStandardNewPage />, { membership: restrictedTo("quality_standard:update", "quality_standard:read") });
    expect((await screen.findAllByText("Você não tem permissão para ver os produtos.")).length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Salvar padrão" })).toBeDisabled();
  });

  it("is not available to a member who may only read, and shows the standard as text", async () => {
    serveQualityStandards([aQualityStandard({ product_id: SOY_ID })]);
    const first = renderPage(<QualityStandardNewPage />, { membership: restrictedTo("quality_standard:read") });
    expect(await screen.findByRole("heading", { name: /permissão/i })).toBeInTheDocument();
    first.unmount();

    renderPage(<QualityStandardEditPage productId={SOY_ID} />, { membership: restrictedTo("quality_standard:read") });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByText("Umidade: até 14,00 %")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /Nome do item/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover o padrão" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar padrão" })).not.toBeInTheDocument();
  });
});

describe("The standard on the contract (AC-2 to AC-7, AC-9)", () => {
  async function toExtras(kind: "Compra" | "Venda") {
    await fillAbout(kind);
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(kind === "Venda" ? STEP_NAMES.saleExtras : STEP_NAMES.purchaseExtras);
  }

  it("never sends the items of a sale contract that became a purchase contract", async () => {
    const { bodies } = setupContractForm({ standards: [aQualityStandard({ product_id: SOY_ID })] });
    renderPage(<ContractCreatePage />);
    await toExtras("Venda");
    const umidade = await screen.findByRole("textbox", { name: "Limite do item 1" });
    await userEvent.clear(umidade);
    await userEvent.type(umidade, "13");
    for (let step = 0; step < 4; step += 1) await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await userEvent.click(screen.getByRole("radio", { name: "Compra" }));
    await userEvent.click(screen.getByRole("combobox", { name: /Produtor|Parceiro/ }));
    await userEvent.click(await screen.findByRole("option", { name: /^Produtor A/ }));
    await continueTo(STEP_NAMES.price);
    await continueTo(STEP_NAMES.payment);
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    expect(screen.queryByRole("group", { name: "Padrão de classificação" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("quality_items");
  });

  it("never writes the company's standard when the trader changes an item on the contract", async () => {
    const standardWrites: unknown[] = [];
    const { bodies } = setupContractForm({ standards: [aQualityStandard({ product_id: SOY_ID })] });
    server.use(
      http.patch("/quality-standards/{product_id}", async ({ request, response }) => {
        standardWrites.push(await request.json());
        return response(200).json({ data: aQualityStandard({ product_id: SOY_ID }) });
      }),
    );
    renderPage(<ContractCreatePage />);
    await toExtras("Venda");
    const umidade = await screen.findByRole("textbox", { name: "Limite do item 1" });
    expect(umidade).toHaveValue("14,00");
    await userEvent.clear(umidade);
    await userEvent.type(umidade, "13");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.quality_items).toEqual([
      { name: "Umidade", limit: { kind: "maximum", value: "13.00", unit: "percent" } },
      { name: "Insetos vivos", limit: { kind: "yes_no", allowed: false } },
    ]);
    expect(standardWrites).toEqual([]);
  });

  it("sends an empty list when the trader removes every item the standard brought", async () => {
    const { bodies } = setupContractForm({ standards: [aQualityStandard({ product_id: SOY_ID })] });
    renderPage(<ContractCreatePage />);
    await toExtras("Venda");
    await userEvent.click(await screen.findByRole("button", { name: "Remover o item 2" }));
    await userEvent.click(screen.getByRole("button", { name: "Remover o item 1" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.quality_items).toEqual([]);
  });

  it("goes back to the company's standard after the trader changed the list, only after confirming", async () => {
    setupContractForm({ standards: [aQualityStandard({ product_id: SOY_ID })] });
    renderPage(<ContractCreatePage />);
    await toExtras("Venda");
    expect(screen.queryByRole("button", { name: "Voltar ao padrão da companhia" })).not.toBeInTheDocument();
    const umidade = await screen.findByRole("textbox", { name: "Limite do item 1" });
    await userEvent.clear(umidade);
    await userEvent.type(umidade, "13");
    await userEvent.click(screen.getByRole("button", { name: "Voltar ao padrão da companhia" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Voltar ao padrão da companhia?" });
    expect(dialog).toHaveAccessibleDescription("Os itens que você mudou neste contrato serão trocados pelos do padrão.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    expect(screen.getByRole("textbox", { name: "Limite do item 1" })).toHaveValue("13");
    await userEvent.click(screen.getByRole("button", { name: "Voltar ao padrão da companhia" }));
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Voltar ao padrão" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Limite do item 1" })).toHaveValue("14,00"));
    expect(screen.queryByRole("button", { name: "Voltar ao padrão da companhia" })).not.toBeInTheDocument();
  });

  it("lets an open contract with deliveries change its items, and sends the whole list", async () => {
    setupContractForm();
    const contract = aSaleContract({
      delivered: sacks(200),
      pricing: "fixed",
      price_per_sack: 6_500,
      payment_modality: "on_delivery",
      payment_term_days: null,
      quality_items: [aQualityItem()],
    });
    serveContract(() => contract);
    const patches: Record<string, unknown>[] = [];
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        patches.push((await request.json()) as Record<string, unknown>);
        return response(200).json({ data: contract });
      }),
    );
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    expect(await screen.findByText("Mudar os itens vale só para este contrato. O padrão da companhia não muda.")).toBeInTheDocument();
    const umidade = screen.getByRole("textbox", { name: "Limite do item 1" });
    expect(umidade).toHaveValue("14,00");
    await userEvent.clear(umidade);
    await userEvent.type(umidade, "13");
    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome do item 2" }), "Impurezas");
    await userEvent.type(screen.getByRole("textbox", { name: "Limite do item 2" }), "1");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(patches).toEqual([
        {
          quality_items: [
            { name: "Umidade", limit: { kind: "maximum", value: "13.00", unit: "percent" } },
            { name: "Impurezas", limit: { kind: "maximum", value: "1.00", unit: "percent" } },
          ],
        },
      ]),
    );
  });

  it("gives a sale contract registered before the standard its first items, and sends nothing when it stays empty", async () => {
    setupContractForm();
    const contract = aSaleContract({ quality_items: [], pricing: "fixed", price_per_sack: 6_500, payment_modality: "on_delivery", payment_term_days: null });
    serveContract(() => contract);
    const patches: Record<string, unknown>[] = [];
    server.use(
      http.patch("/contracts/{id}", async ({ request, response }) => {
        patches.push((await request.json()) as Record<string, unknown>);
        return response(200).json({ data: contract });
      }),
    );
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    await screen.findByText("Nenhum item.", { exact: false });
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(patches).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Adicionar item" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Nome do item 1" }), "Umidade");
    await userEvent.type(screen.getByRole("textbox", { name: "Limite do item 1" }), "14");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(patches).toEqual([
        { quality_items: [{ name: "Umidade", limit: { kind: "maximum", value: "14.00", unit: "percent" } }] },
      ]),
    );
  });

  it("shows a purchase contract without a standard section on its edit page", async () => {
    setupContractForm();
    serveContract(() => aContract());
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    await screen.findByRole("heading", { level: 2, name: "Corretor (opcional)" });
    expect(screen.queryByRole("group", { name: "Padrão de classificação" })).not.toBeInTheDocument();
  });

  it("puts the refusal of an item of a closed contract in an alert at the top with a way to reload", async () => {
    setupContractForm();
    const contract = aSaleContract({
      pricing: "fixed",
      price_per_sack: 6_500,
      payment_modality: "on_delivery",
      payment_term_days: null,
      quality_items: [aQualityItem()],
    });
    serveContract(() => contract);
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("contract_closed", "O contrato está encerrado e não recebe novas entregas, fixações ou ligações.")),
      ),
    );
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);
    const umidade = await screen.findByRole("textbox", { name: "Limite do item 1" });
    await userEvent.clear(umidade);
    await userEvent.type(umidade, "13");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = (
      await screen.findByText(/O contrato está encerrado e não recebe novas entregas, fixações ou ligações\./)
    ).closest("[role='alert']");
    expect(alert).not.toBeNull();
    expect(within(alert as HTMLElement).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });
});
