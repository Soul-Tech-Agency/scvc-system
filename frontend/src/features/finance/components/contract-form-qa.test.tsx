import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { BUYER_ID, CONTRACT_ID, HARVEST_ID, PRODUCER_ID, SOY_ID, aContract, sacks } from "../test/factories";
import { renderPage, serveContract, serveHarvests, servePartners, serveProducts } from "../test/helpers";
import { ContractCreatePage, ContractEditPage } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const today = todayInBrasilia();
const current = aHarvest({ id: HARVEST_ID, name: "Soja 2026/27", starts_on: addDays(today, -30), ends_on: addDays(today, 120) });
const second = aHarvest({ id: "h-second", name: "Soja 2026/27 safrinha", starts_on: addDays(today, -10), ends_on: addDays(today, 200) });

function plain(element: HTMLElement | null): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

function setup(harvests = [current]) {
  servePartners([
    aPartner({ id: BUYER_ID, name: "Empresa B", types: ["customer"] }),
    aPartner({ id: PRODUCER_ID, name: "Produtor A" }),
  ]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests(harvests);
  const bodies: unknown[] = [];
  server.use(
    http.post("/contracts", async ({ request, response }) => {
      bodies.push(await request.json());
      return response(201).json({ data: aContract({ id: CONTRACT_ID }) });
    }),
  );
  return bodies;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fillBasics(kind: "Compra" | "Venda" = "Compra") {
  await userEvent.click(screen.getByRole("radio", { name: kind }));
  await choose(kind === "Compra" ? "Produtor" : "Comprador", kind === "Compra" ? "Produtor A" : "Empresa B");
  await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
  await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "500");
}

beforeEach(() => resetNavigation());

describe("Cadastrar contrato: what changes when a choice changes", () => {
  it("clears the partner and the adicional when the kind changes", async () => {
    setup();
    renderPage(<ContractCreatePage />);
    await userEvent.click(screen.getByRole("radio", { name: "Compra" }));
    await choose("Produtor", "Produtor A");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    const premium = screen.getByRole("textbox", { name: /Adicional sobre a lousa/ });
    await userEvent.clear(premium);
    await userEvent.type(premium, "250");
    expect(premium).toHaveValue("2,50");

    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    expect(screen.queryByRole("textbox", { name: /Adicional sobre a lousa/ })).not.toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Comprador" })).not.toHaveTextContent("Produtor A");

    await userEvent.click(screen.getByRole("radio", { name: "Compra" }));
    expect(screen.getByRole("textbox", { name: /Adicional sobre a lousa/ })).toHaveValue("0,00");
    expect(screen.getByRole("combobox", { name: "Produtor" })).not.toHaveTextContent("Produtor A");
  });

  it("clears the harvest when the product changes to another", async () => {
    setup();
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json({
          data: [aProduct({ id: SOY_ID }), aProduct({ id: "p-corn", name: "Milho", subcategory: "corn" })],
          meta: { page: 1, per_page: 20, total: 2 },
        }),
      ),
    );
    renderPage(<ContractCreatePage />);
    await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await choose("Produto", "Milho");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).not.toHaveTextContent("Soja 2026/27"));
  });

  it("does not suggest a harvest when two of the crop are in progress", async () => {
    setup([current, second]);
    renderPage(<ContractCreatePage />);
    await choose("Produto", "Soja");
    await screen.findByRole("combobox", { name: "Safra" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toBeEnabled());
    expect(screen.getByRole("combobox", { name: "Safra" })).not.toHaveTextContent("Soja 2026/27");
    expect(screen.queryByText("Sugerida")).not.toBeInTheDocument();
  });

  it("forgets the days when the term becomes a date and the date when it becomes days", async () => {
    setup();
    renderPage(<ContractCreatePage />);
    await fillBasics("Compra");
    await userEvent.click(screen.getByRole("radio", { name: "A prazo" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Dias" }), "30");
    await userEvent.click(screen.getByRole("radio", { name: "Numa data fixa" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Data de vencimento" }), "10052099");
    await userEvent.click(screen.getByRole("radio", { name: "Dias depois de cada compra" }));
    expect(screen.getByRole("textbox", { name: "Dias" })).toHaveValue("");
    await userEvent.click(screen.getByRole("radio", { name: "Numa data fixa" }));
    expect(screen.getByRole("textbox", { name: "Data de vencimento" })).toHaveValue("");
  });

  it("tells one day in the singular and zero days as the same day", async () => {
    setup();
    renderPage(<ContractCreatePage />);
    await fillBasics("Compra");
    await userEvent.click(screen.getByRole("radio", { name: "Preço fixo" }));
    await userEvent.click(screen.getByRole("radio", { name: "A prazo" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Dias" }), "1");
    await waitFor(() => expect(screen.getAllByText("Cada compra é paga 1 dia depois dela.")[0]).toBeInTheDocument());
    await userEvent.clear(screen.getByRole("textbox", { name: "Dias" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Dias" }), "0");
    await waitFor(() => {
      const sentence = screen.getAllByText(/^Cada compra é paga/)[0] as HTMLElement;
      expect(plain(sentence)).toMatch(/no mesmo dia/);
    });
  });

  it("keeps the explanation of a modality tied to its radio", async () => {
    setup();
    renderPage(<ContractCreatePage />);
    const sobreRodas = screen.getByRole("radio", { name: "Sobre rodas" });
    expect(sobreRodas).toHaveAccessibleDescription("Paga no dia da entrega.");
    expect(screen.getByRole("radio", { name: "Por fixação" })).toHaveAccessibleDescription(/Só vale para preço a fixar\./);
    expect(screen.getByRole("radio", { name: "Venda" })).toHaveAccessibleDescription("Você vende o grão a um comprador.");
  });
});

describe("Cadastrar contrato: the numbers", () => {
  it("refuses days that are too large and asks for them when empty", async () => {
    setup();
    renderPage(<ContractCreatePage />);
    await fillBasics("Compra");
    await userEvent.click(screen.getByRole("radio", { name: "A prazo" }));
    const days = screen.getByRole("textbox", { name: "Dias" });
    await userEvent.type(days, "99999999999999999999");
    await userEvent.tab();
    expect(await screen.findByText("Use um número inteiro, de 0 em diante.")).toBeInTheDocument();
    await userEvent.clear(days);
    await userEvent.type(days, "abc");
    expect(days).toHaveValue("");
    await userEvent.tab();
    expect(await screen.findByText("Informe os dias. Use 0 para o mesmo dia.")).toBeInTheDocument();
  });

  it("refuses a delivery that ends before it starts", async () => {
    const bodies = setup();
    renderPage(<ContractCreatePage />);
    await fillBasics("Compra");
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6000");
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    const until = screen.getByRole("textbox", { name: "Até" });
    await userEvent.clear(until);
    await userEvent.type(until, "01012000");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect(await screen.findByText("A data final não pode ser antes da inicial.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);
  });

  it("refuses a quantity and a price that the browser cannot keep exact", async () => {
    const bodies = setup();
    renderPage(<ContractCreatePage />);
    await fillBasics("Compra");
    const quantity = screen.getByRole("textbox", { name: "Quantidade" });
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "99999999999999999999");
    await userEvent.tab();
    expect(await screen.findByText("Quantidade grande demais. Confira o número.")).toBeInTheDocument();
    const price = screen.getByRole("textbox", { name: "Preço por saca" });
    await userEvent.type(price, "99999999999999999999");
    await userEvent.tab();
    expect(await screen.findByText("Valor grande demais. Confira o número.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect(bodies).toHaveLength(0);
  });

  it("sends the grams of a quantity typed in kilos", async () => {
    const bodies = setup();
    renderPage(<ContractCreatePage />);
    await userEvent.click(screen.getByRole("radio", { name: "Compra" }));
    await choose("Produtor", "Produtor A");
    await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await userEvent.click(screen.getByRole("combobox", { name: /unidade/i }));
    await userEvent.click(await screen.findByRole("option", { name: "kg" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "120000");
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6000");
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    const until = screen.getByRole("textbox", { name: "Até" });
    await userEvent.clear(until);
    await userEvent.type(until, "30042099");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ quantity: sacks(2_000), price_per_sack: 6_000, payment_modality: "on_delivery" });
    expect(bodies[0]).not.toHaveProperty("payment_term_days");
    expect(bodies[0]).not.toHaveProperty("payment_due_on");
    expect(bodies[0]).not.toHaveProperty("premium");
  });

  it("submits with Enter from the days field and sends only the days", async () => {
    const bodies = setup();
    renderPage(<ContractCreatePage />);
    await fillBasics("Venda");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    await userEvent.click(screen.getByRole("radio", { name: "Por fixação" }));
    const until = screen.getByRole("textbox", { name: "Até" });
    await userEvent.clear(until);
    await userEvent.type(until, "30042099");
    const days = screen.getByRole("textbox", { name: "Dias" });
    await userEvent.clear(days);
    await userEvent.type(days, "7{Enter}");
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ pricing: "to_be_fixed", payment_modality: "on_fixation", payment_term_days: 7 });
    expect(bodies[0]).not.toHaveProperty("price_per_sack");
  });
});

describe("Cadastrar contrato: what the API refuses", () => {
  async function submitRefused(status: number, code: string, message: string, field?: string) {
    setup();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(status as 422).json(errorBody(code, message, field) as never),
      ),
    );
    renderPage(<ContractCreatePage />);
    await fillBasics("Compra");
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6000");
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    const until = screen.getByRole("textbox", { name: "Até" });
    await userEvent.clear(until);
    await userEvent.type(until, "30042099");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
  }

  it("puts an invalid modality under the modality", async () => {
    await submitRefused(422, "invalid", "Esta modalidade não vale para este preço.", "payment_modality");
    expect(await screen.findByText("Esta modalidade não vale para este preço.")).toBeInTheDocument();
  });

  it("puts a product that is not grain under the product", async () => {
    await submitRefused(422, "product_not_grain", "Escolha um produto do tipo grão.");
    expect(await screen.findByText("Escolha um produto do tipo grão.")).toBeInTheDocument();
  });

  it("shows a missing partner in an alert at the top with the summary", async () => {
    await submitRefused(404, "not_found", "Registro não encontrado.");
    const alerts = await screen.findAllByRole("alert");
    expect(alerts.some((alert) => alert.textContent?.includes("Registro não encontrado."))).toBe(true);
  });

  it("toasts a lost connection and keeps what was typed", async () => {
    const error = vi.spyOn(notify, "error");
    setup();
    server.use(http.post("/contracts", () => Response.error()));
    renderPage(<ContractCreatePage />);
    await fillBasics("Compra");
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6000");
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    const until = screen.getByRole("textbox", { name: "Até" });
    await userEvent.clear(until);
    await userEvent.type(until, "30042099");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("500");
    expect(router.push).not.toHaveBeenCalled();
  });
});

describe("Editar contrato: what the API refuses", () => {
  function editSetup(contract: ReturnType<typeof aContract>) {
    setup();
    serveContract(() => contract);
  }

  it("offers to reload when the contract got a link meanwhile", async () => {
    editSetup(aContract());
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(
          errorBody("contract_linked", "A safra não pode mudar enquanto o contrato tem ligações com outros contratos."),
        ),
      ),
    );
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    const notes = await screen.findByRole("textbox", { name: /Observações/ });
    await userEvent.type(notes, "Nova");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = (await screen.findByText(/A safra não pode mudar enquanto/)).closest<HTMLElement>("[role=alert]");
    expect(alert).not.toBeNull();
    expect(within(alert as HTMLElement).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(notes).toHaveValue("Nova");
  });

  it("offers to reload on a conflict and keeps the typed notes", async () => {
    editSetup(aContract());
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O contrato mudou ao mesmo tempo. Atualize e tente de novo.")),
      ),
    );
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    const notes = await screen.findByRole("textbox", { name: /Observações/ });
    await userEvent.type(notes, "Nova");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = (await screen.findByText(/O contrato mudou ao mesmo tempo/)).closest<HTMLElement>("[role=alert]");
    expect(within(alert as HTMLElement).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(notes).toHaveValue("Nova");
  });

  it("shows the not found state for a contract that does not exist", async () => {
    setup();
    serveContract(() => null);
    renderPage(<ContractEditPage id="missing" />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para contratos" })).toBeInTheDocument();
  });

  it("opens read only for a member who may only read the contract", async () => {
    editSetup(aContract());
    const { restrictedTo } = await import("@/test/render");
    renderPage(<ContractEditPage id={CONTRACT_ID} />, {
      membership: restrictedTo("contract:read", "partner:read", "product:read", "harvest:read"),
    });
    await screen.findByRole("heading", { level: 1, name: "Contrato de compra · Produtor A" });
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
  });
});
