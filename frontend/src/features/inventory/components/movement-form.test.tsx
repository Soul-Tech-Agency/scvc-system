import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import {
  aCompany,
  aHarvest,
  aMovement,
  aPartner,
  aProduct,
  aStockBalance,
  errorBody,
  pageOf,
} from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import {
  renderPage,
  serveBalances,
  serveFinanceWithoutSettlements,
  servePartners,
} from "../test/helpers";
import { continueStep, stepHeading } from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const soja = aProduct({ id: "p1" });
const oldHarvest = aHarvest({ id: "h1" });
const newHarvest = aHarvest({ id: "h2", name: "Soja 2026/27", starts_on: "2026-09-01", ends_on: "2099-04-30" });
const joao = aPartner({ id: "pj" });
const dieselBalance = aStockBalance({
  product_id: "d1",
  product_name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
  quantity: 3_000_000,
  value: 1_830_000,
  average_cost: 610,
});
const grainBalances = [
  aStockBalance({ harvest_id: "h1", harvest_name: "Soja 2025/26", quantity: 8_000_000 }),
  aStockBalance({ harvest_id: "h2", harvest_name: "Soja 2026/27", quantity: 2_000_000 }),
  aStockBalance({ harvest_id: null, harvest_name: null, quantity: 500_000 }),
];

const PRODUCT_STEP = "Produto e quantidade";

let products = [diesel, soja];
let bodies: unknown[] = [];

function serveCatalog() {
  server.use(
    http.get("/products", ({ response }) => response(200).json(pageOf(products, 20))),
    http.get("/products/{id}", ({ params, response }) => {
      const product = products.find((each) => each.id === params.id);
      return product
        ? response(200).json({ data: product })
        : response(404).json(errorBody("not_found", "Registro não encontrado."));
    }),
    http.get("/harvests", ({ request, response }) => {
      const crop = new URL(request.url).searchParams.get("crop");
      const rows = [newHarvest, oldHarvest].filter((harvest) => !crop || harvest.crop === crop);
      return response(200).json(pageOf(rows));
    }),
    http.get("/harvests/{id}", ({ params, response }) =>
      response(200).json({ data: params.id === "h1" ? oldHarvest : newHarvest }),
    ),
    http.get("/companies", ({ response }) => response(200).json(pageOf([aCompany()]))),
    http.post("/movements", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ negative_balances: [], data: aMovement() });
    }),
  );
  servePartners([joao]);
  serveFinanceWithoutSettlements();
  serveBalances((query) => (query.get("product_id") === "d1" ? [dieselBalance] : grainBalances));
}

async function chooseKind(name: string) {
  await userEvent.click(await screen.findByRole("radio", { name }));
}

async function chooseProduct(name: RegExp) {
  await userEvent.click(await screen.findByRole("combobox", { name: "Produto" }));
  await userEvent.click(await screen.findByRole("option", { name }));
}

function quantity() {
  return screen.getByRole("textbox", { name: "Quantidade" });
}

describe("MovementFormPage", () => {
  beforeEach(() => {
    resetNavigation();
    products = [diesel, soja];
    bodies = [];
    serveCatalog();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-15T15:00:00Z"));
  });

  afterEach(() => vi.useRealTimers());

  it("opens on the kind step alone, then shows the step of the chosen kind", async () => {
    renderPage(<MovementFormPage />);

    expect(screen.getByRole("heading", { level: 1, name: "Registrar movimento" })).toBeInTheDocument();
    await stepHeading("Tipo");
    expect(screen.getByText("Etapa 1 de 2")).toBeInTheDocument();
    expect(screen.getByText("Escolha o tipo de movimento para continuar.")).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Produto" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Registrar/ })).toBeNull();

    await chooseKind("Saída");

    expect(screen.getByText("Tira do estoque: venda, uso na lavoura ou outra retirada.")).toBeInTheDocument();
    expect(screen.getByText("Campos de saída mostrados")).toBeInTheDocument();
    await continueStep(PRODUCT_STEP);
    expect(screen.getByText("Etapa 2 de 2")).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Produto" })).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "De quem é o estoque" })).toHaveTextContent("Estoque da companhia");
    expect(screen.getByRole("button", { name: "Registrar saída" })).toBeInTheDocument();
  });

  it("asks for the kind before leaving the first step", async () => {
    renderPage(<MovementFormPage />);
    await stepHeading("Tipo");

    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText("Escolha o tipo de movimento.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2 })).toHaveTextContent("Tipo");
  });

  it("registers an exit of a supply with the available balance, the estimate, and the harvest in progress", async () => {
    const success = vi.spyOn(notify, "success");
    renderPage(<MovementFormPage />);

    await chooseKind("Saída");
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);

    expect(await screen.findByText("Disponível: 3.000 L")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Usar tudo" }));
    expect(quantity()).toHaveValue("3000");
    await userEvent.clear(quantity());
    await userEvent.type(quantity(), "1200");
    expect(screen.getByText("Custo estimado: R$ 7.320,00 (custo médio de R$ 6,10 por L)")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Usado na safra (opcional)" })).toHaveTextContent("Soja 2026/27"),
    );
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
    expect(bodies).toEqual([
      {
        kind: "exit",
        used_in_harvest_id: "h2",
        lines: [{ product_id: "d1", owner_id: null, harvest_id: null, quantity: 1_200_000 }],
      },
    ]);
    expect(success).toHaveBeenCalledWith("Saída registrada.");
  });

  it("suggests the harvest of an entry of grain by the date, and takes sacas", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=entry&produto=p1" });

    await stepHeading(PRODUCT_STEP);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    expect(screen.getByText("Sugerida")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Custo total" })).toBeNull();
    await userEvent.click(screen.getByRole("combobox", { name: "Unidade" }));
    await userEvent.click(await screen.findByRole("option", { name: "sc" }));
    await userEvent.type(quantity(), "100,5");
    await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      kind: "entry",
      lines: [{ product_id: "p1", owner_id: null, harvest_id: "h2", quantity: 6_030_000 }],
    });
  });

  it("suggests the oldest harvest with the whole quantity for an exit of grain", async () => {
    serveBalances(() => [
      aStockBalance({ harvest_id: "h1", harvest_name: "Soja 2025/26", quantity: 2_000_000 }),
      aStockBalance({ harvest_id: "h2", harvest_name: "Soja 2026/27", quantity: 8_000_000 }),
      aStockBalance({ harvest_id: null, harvest_name: null, quantity: 500_000 }),
    ]);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1" });

    await stepHeading(PRODUCT_STEP);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    expect(screen.getByText("Sugerida")).toBeInTheDocument();
    await userEvent.type(quantity(), "3000");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    expect(screen.getByText("Disponível: 8.000 kg")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("combobox", { name: "Safra" }));
    expect(await screen.findByRole("option", { name: /Sem safra/ })).toHaveTextContent("500 kg");
    await userEvent.click(screen.getByRole("option", { name: /Sem safra/ }));
    expect(screen.queryByText("Sugerida")).toBeNull();
    await userEvent.clear(quantity());
    await userEvent.type(quantity(), "100");
    expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Sem safra");
  });

  it("keeps the suggested harvest once the person chooses it again", async () => {
    serveBalances(() => [
      aStockBalance({ harvest_id: "h1", harvest_name: "Soja 2025/26", quantity: 2_000_000 }),
      aStockBalance({ harvest_id: "h2", harvest_name: "Soja 2026/27", quantity: 8_000_000 }),
    ]);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1" });

    await stepHeading(PRODUCT_STEP);
    const harvest = await screen.findByRole("combobox", { name: "Safra" });
    await waitFor(() => expect(harvest).toHaveTextContent("Soja 2025/26"));
    await userEvent.click(harvest);
    await userEvent.click(await screen.findByRole("option", { name: /Soja 2025\/26/ }));
    expect(screen.queryByText("Sugerida")).toBeNull();
    await userEvent.type(quantity(), "3000");

    expect(quantity()).toHaveValue("3000");
    expect(harvest).toHaveTextContent("Soja 2025/26");
    expect(screen.getByText("Disponível: 2.000 kg")).toBeInTheDocument();
  });

  it("suggests no harvest when none covers the quantity alone, says so, and lets the person choose", async () => {
    serveBalances(() => [
      aStockBalance({ harvest_id: "h1", harvest_name: "Soja 2025/26", quantity: 3_600_000 }),
      aStockBalance({ harvest_id: "h2", harvest_name: "Soja 2026/27", quantity: 3_600_000 }),
    ]);
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&produto=p1" });

    await stepHeading(PRODUCT_STEP);
    const harvest = await screen.findByRole("combobox", { name: "Safra" });
    await waitFor(() => expect(harvest).toHaveTextContent("Soja 2025/26"));
    await userEvent.type(quantity(), "6000");

    await waitFor(() =>
      expect(harvest).toHaveAccessibleDescription(
        "Nenhuma safra sozinha cobre essa quantidade. Escolha de qual safra sai.",
      ),
    );
    expect(harvest).not.toHaveTextContent(/Soja|Sem safra/);
    expect(screen.queryByText("Sugerida")).toBeNull();
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    expect(await screen.findByText("Escolha a safra ou marque Sem safra.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.click(harvest);
    await userEvent.click(await screen.findByRole("option", { name: /Soja 2026\/27/ }));
    expect(harvest).toHaveTextContent("Soja 2026/27");
    expect(screen.queryByText(/Nenhuma safra sozinha/)).toBeNull();
  });

  it("asks for the total cost of an entry outside grain and shows the cost per unit", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=entry" });

    await stepHeading(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "2000");
    await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));
    expect(await screen.findByText("Informe o custo. Use R$ 0,00 se não houver.")).toBeInTheDocument();

    await userEvent.type(screen.getByRole("textbox", { name: "Custo total" }), "1200000");
    expect(screen.getByText("Custo por L: R$ 6,00")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Registrar entrada" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      kind: "entry",
      lines: [{ product_id: "d1", owner_id: null, harvest_id: null, quantity: 2_000_000, cost: 1_200_000 }],
    });
  });

  it("puts insufficient stock under the quantity with what is available", async () => {
    server.use(
      http.post("/movements", ({ response }) =>
        response(422).json(errorBody("insufficient_stock", "Saldo insuficiente.")),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=loss" });

    await stepHeading(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await screen.findByText("Disponível: 3.000 L");
    await userEvent.type(quantity(), "5000");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Vazamento");
    await userEvent.click(screen.getByRole("button", { name: "Registrar perda" }));

    expect(await screen.findByText("Saldo insuficiente.")).toBeInTheDocument();
    expect(screen.getByText("Disponível: 3.000 L.")).toBeInTheDocument();
    await waitFor(() => expect(quantity()).toHaveFocus());
    expect(router.push).not.toHaveBeenCalled();
  });

  it("maps an invalid line field to its field", async () => {
    server.use(
      http.post("/movements", ({ response }) =>
        response(422).json(errorBody("invalid", "Quantidade grande demais.", "lines.0.quantity")),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await stepHeading(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "1");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByText("Quantidade grande demais.")).toBeInTheDocument();
    expect(quantity()).toHaveAttribute("aria-invalid", "true");
  });

  it("shows a 404 without field at the top and clears what no longer exists", async () => {
    server.use(
      http.post("/movements", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await stepHeading(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "1");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    const alert = await screen.findByText("Registro não encontrado.");
    await waitFor(() => expect(alert.closest("[role=alert]")).toHaveFocus());
    products = [soja];
    await userEvent.click(screen.getByRole("button", { name: "Atualizar listas" }));

    await waitFor(() => expect(screen.queryByText("Registro não encontrado.")).toBeNull());
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Escolha o produto");
  });

  it("shows a forbidden answer at the top of the step", async () => {
    server.use(
      http.post("/movements", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await stepHeading(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "1");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Você não tem permissão para esta ação.");
  });

  it("asks an adjustment for its direction on the first step and its reason on the second", async () => {
    renderPage(<MovementFormPage />);

    await chooseKind("Ajuste");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Escolha se o saldo aumenta ou diminui.")).toBeInTheDocument();
    expect(screen.queryByText("Escolha o produto.")).toBeNull();

    await userEvent.click(screen.getByRole("radio", { name: "Diminuir o saldo" }));
    await continueStep(PRODUCT_STEP);
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));
    expect(await screen.findByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByText("Informe a quantidade.")).toBeInTheDocument();
    expect(screen.getByText("Informe o motivo.")).toBeInTheDocument();

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "10");
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Contagem de outubro");
    await userEvent.click(screen.getByRole("button", { name: "Registrar ajuste" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      kind: "adjustment",
      direction: "decrease",
      reason: "Contagem de outubro",
      lines: [{ product_id: "d1", owner_id: null, harvest_id: null, quantity: 10_000 }],
    });
  });

  it("registers a correction between owners in three steps", async () => {
    renderPage(<MovementFormPage />);

    await chooseKind("Transferência");
    expect(screen.getByText("Etapa 1 de 3")).toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Para outra companhia" })).toBeDisabled();
    expect(screen.getByText("Você não tem outra companhia do mesmo dono.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Correção de dono ou safra" }));
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "100");
    await continueStep("Para onde");
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
    expect(await screen.findByText("Escolha outro dono ou outra safra para o destino.")).toBeInTheDocument();

    const para = screen.getByRole("group", { name: "Para" });
    await userEvent.click(within(para).getByRole("combobox", { name: "Dono" }));
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Lançado no dono errado");
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "correction",
      reason: "Lançado no dono errado",
      lines: [
        { product_id: "d1", owner_id: null, harvest_id: null, quantity: 100_000 },
        { product_id: "d1", owner_id: "pj", harvest_id: null, quantity: 100_000 },
      ],
    });
  });

  it("registers a sale from the company's stock to the buyer", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await stepHeading("Tipo");
    await userEvent.click(await screen.findByRole("radio", { name: "Venda" }));
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "50");
    expect(within(screen.getByRole("group", { name: "De" })).getByText("Estoque da companhia")).toBeInTheDocument();
    await continueStep("Para onde");
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
    expect(await screen.findByText("Escolha o parceiro que comprou.")).toBeInTheDocument();

    await userEvent.click(within(screen.getByRole("group", { name: "Para" })).getByRole("combobox", { name: "Dono" }));
    await userEvent.click(await screen.findByRole("option", { name: /João da Silva/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "sale",
      lines: [
        { product_id: "d1", owner_id: null, harvest_id: null, quantity: 50_000 },
        { product_id: "d1", owner_id: "pj", harvest_id: null, quantity: 50_000 },
      ],
    });
  });

  it("transfers to a company of the same owner, preselecting the product with the same name", async () => {
    const sister = aCompany({ id: "c2", name: "Cerealista Filial", document: "11222333000262" });
    const stranger = aCompany({ id: "c3", name: "Outra Empresa", document: "44555666000100" });
    const sisterDiesel = aProduct({ id: "d2", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
    const headers: (string | null)[] = [];
    server.use(
      http.get("/companies", ({ response }) => response(200).json(pageOf([aCompany(), sister, stranger]))),
      http.get("/products", ({ request, response }) => {
        const company = request.headers.get("X-Company-Id");
        headers.push(company);
        return response(200).json(pageOf(company === "c2" ? [sisterDiesel] : products, 20));
      }),
      http.get("/products/{id}", ({ params, request, response }) => {
        const pool = request.headers.get("X-Company-Id") === "c2" ? [sisterDiesel] : products;
        const product = pool.find((each) => each.id === params.id);
        return product
          ? response(200).json({ data: product })
          : response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Para outra companhia" }));
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "10");
    await continueStep("Para onde");
    await userEvent.click(screen.getByRole("combobox", { name: "Companhia de destino" }));
    expect(screen.queryByRole("option", { name: "Outra Empresa" })).toBeNull();
    await userEvent.click(await screen.findByRole("option", { name: "Cerealista Filial" }));

    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Produto no destino" })).toHaveTextContent("Diesel S10"),
    );
    expect(headers).toContain("c2");
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      kind: "transfer",
      lines: [
        { product_id: "d1", owner_id: null, harvest_id: null, quantity: 10_000 },
        { company_id: "c2", product_id: "d2", owner_id: null, harvest_id: null, quantity: 10_000 },
      ],
    });
  });

  it("puts companies_not_same_owner under the destination company", async () => {
    const sister = aCompany({ id: "c2", name: "Cerealista Filial", document: "11222333000262" });
    server.use(
      http.get("/companies", ({ response }) => response(200).json(pageOf([aCompany(), sister]))),
      http.post("/movements", ({ response }) =>
        response(422).json(
          errorBody(
            "companies_not_same_owner",
            "A companhia de destino não é do mesmo dono. Entre donos diferentes, o grão vai como venda.",
          ),
        ),
      ),
    );
    renderPage(<MovementFormPage />, { searchParams: "?tipo=transfer" });

    await userEvent.click(await screen.findByRole("radio", { name: "Para outra companhia" }));
    await continueStep(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "10");
    await continueStep("Para onde");
    await userEvent.click(screen.getByRole("combobox", { name: "Companhia de destino" }));
    await userEvent.click(await screen.findByRole("option", { name: "Cerealista Filial" }));
    await userEvent.click(screen.getByRole("combobox", { name: "Produto no destino" }));
    await userEvent.click(await screen.findByRole("option", { name: /^Diesel S10/ }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));

    expect(
      await screen.findByText("A companhia de destino não é do mesmo dono. Entre donos diferentes, o grão vai como venda."),
    ).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Companhia de destino" })).toHaveAttribute("aria-invalid", "true");
  });

  it("registers and starts another, keeping the kind, the owner, and the harvest of use", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit&usada_na_safra=h1" });

    await stepHeading(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "5");
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]);

    expect(await screen.findByText(/^Saída registrada\. Formulário limpo\. Etapa 2 de 2\./)).toBeInTheDocument();
    expect(bodies).toHaveLength(1);
    expect(router.push).not.toHaveBeenCalled();
    expect(screen.getByRole("combobox", { name: "Produto" })).toHaveTextContent("Escolha o produto");
    expect(quantity()).toHaveValue("");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Produto" })).toHaveFocus());

    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "2");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toMatchObject({ kind: "exit", used_in_harvest_id: "h1" });
  });

  it("sends the moment the person chose and refuses the future", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await stepHeading(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "1");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    const date = screen.getByRole("textbox", { name: "Data" });
    await userEvent.clear(date);
    await userEvent.type(date, "16102026");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));
    expect(await screen.findByText("A data e a hora não podem ser no futuro.")).toBeInTheDocument();

    await userEvent.clear(date);
    await userEvent.type(date, "14102026");
    const time = screen.getByRole("textbox", { name: "Hora" });
    await userEvent.clear(time);
    await userEvent.type(time, "0730");
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ occurred_at: "2026-10-14T07:30:00-03:00" });
  });

  it("asks for the date instead of dropping a typed time", async () => {
    renderPage(<MovementFormPage />, { searchParams: "?tipo=exit" });

    await stepHeading(PRODUCT_STEP);
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantity(), "1");
    await userEvent.click(screen.getByRole("button", { name: /Mais detalhes/ }));
    await userEvent.clear(screen.getByRole("textbox", { name: "Data" }));
    await userEvent.click(screen.getByRole("button", { name: "Registrar saída" }));

    expect(await screen.findByText("Informe a data.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Data" })).toHaveAttribute("aria-invalid", "true");
    expect(bodies).toEqual([]);
  });

  it("is forbidden without movement:create, and says which list is missing with the button disabled", async () => {
    const { unmount } = renderPage(<MovementFormPage />, { membership: restrictedTo("movement:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    unmount();

    renderPage(<MovementFormPage />, {
      membership: restrictedTo("movement:create"),
      searchParams: "?tipo=exit",
    });
    await stepHeading(PRODUCT_STEP);
    expect(screen.getAllByText("Você não tem permissão para ver os produtos.").length).toBe(2);
    const save = screen.getByRole("button", { name: "Registrar saída" });
    expect(save).toBeDisabled();
    expect(save).toHaveAccessibleDescription("Você não tem permissão para ver os produtos.");
    expect(screen.queryByRole("button", { name: "Registrar e adicionar outro" })).toBeNull();
    expect(bodies).toEqual([]);
  });

  it("offers only entries, exits, sales and other companies to who has only that permission", async () => {
    renderPage(<MovementFormPage />, {
      membership: restrictedTo("stock_entry_exit:create", "product:read"),
      searchParams: "?tipo=loss",
    });

    await stepHeading("Tipo");
    const valuesOf = (name: string) =>
      within(screen.getByRole("group", { name }))
        .getAllByRole("radio")
        .map((radio) => radio.getAttribute("value"));
    expect(valuesOf("Tipo de movimento")).toEqual(["entry", "exit", "transfer"]);
    expect(screen.getByRole("radio", { name: "Entrada" })).not.toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: "Transferência" }));
    expect(valuesOf("Tipo de transferência")).toEqual(["sale", "company"]);
  });

  it("explains on the kind step why Continuar is disabled for a member who cannot read the products", async () => {
    renderPage(<MovementFormPage />, { membership: restrictedTo("movement:create") });

    await stepHeading("Tipo");
    expect(screen.getByText("Você não tem permissão para ver os produtos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
  });
});
