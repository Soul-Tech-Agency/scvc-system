import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { addDays } from "@/lib/period";
import { aHarvest, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import { CONTRACT_ID, SOY_ID, aContract, sacks } from "../test/factories";
import {
  CURRENT_HARVEST,
  STEP_NAMES,
  TODAY,
  choose,
  continueTo,
  fillAbout,
  fillFixedPrice,
  setupContractForm,
  stepHeading,
} from "../test/contract-form";
import { renderPage, serveContract } from "../test/helpers";
import { ContractCreatePage, ContractEditPage } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const second = aHarvest({
  id: "h-second",
  name: "Soja 2026/27 safrinha",
  starts_on: addDays(TODAY, -10),
  ends_on: addDays(TODAY, 200),
});

function plain(element: HTMLElement | null): string {
  return (element?.textContent ?? "").replace(/ /g, " ");
}

async function toPayment(kind: "Compra" | "Venda" = "Compra") {
  await fillAbout(kind);
  await continueTo(STEP_NAMES.price);
  await fillFixedPrice();
  await continueTo(STEP_NAMES.payment);
}

beforeEach(() => resetNavigation());

describe("Cadastrar contrato: what changes when a choice changes", () => {
  it("clears the partner and the adicional when the kind changes", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    const premium = screen.getByRole("textbox", { name: /Adicional sobre a lousa/ });
    await userEvent.clear(premium);
    await userEvent.type(premium, "250");
    expect(premium).toHaveValue("2,50");

    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading(STEP_NAMES.about);
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    expect(screen.getByRole("combobox", { name: "Comprador" })).not.toHaveTextContent("Produtor A");
    await choose("Comprador", "Empresa B");
    await continueTo(STEP_NAMES.price);
    expect(screen.queryByRole("textbox", { name: /Adicional sobre a lousa/ })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading(STEP_NAMES.about);
    await userEvent.click(screen.getByRole("radio", { name: "Compra" }));
    expect(screen.getByRole("combobox", { name: "Produtor" })).not.toHaveTextContent("Produtor A");
    await choose("Produtor", "Produtor A");
    await continueTo(STEP_NAMES.price);
    expect(screen.getByRole("textbox", { name: /Adicional sobre a lousa/ })).toHaveValue("0,00");
  });

  it("clears the harvest when the product changes to another", async () => {
    setupContractForm();
    server.use(
      http.get("/products", ({ response }) =>
        response(200).json({
          data: [aProduct({ id: SOY_ID }), aProduct({ id: "p-corn", name: "Milho", subcategory: "corn" })],
          meta: { page: 1, per_page: 20, total: 2 },
        }),
      ),
    );
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await choose("Produto", "Milho");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).not.toHaveTextContent("Soja 2026/27"));
  });

  it("does not suggest a harvest when two of the crop are in progress", async () => {
    setupContractForm({ harvests: [CURRENT_HARVEST, second] });
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toBeEnabled());
    expect(screen.getByRole("combobox", { name: "Safra" })).not.toHaveTextContent("Soja 2026/27");
    expect(screen.queryByText("Sugerida")).not.toBeInTheDocument();
  });

  it("forgets the days when the term becomes a date and the date when it becomes days", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await toPayment();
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
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await toPayment();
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

  it("keeps the explanation of a kind and of a modality tied to its radio", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    expect(screen.getByRole("radio", { name: "Venda" })).toHaveAccessibleDescription("Você vende o grão a um comprador.");
    await toPayment();
    expect(screen.getByRole("radio", { name: "Sobre rodas" })).toHaveAccessibleDescription("Paga no dia da entrega.");
    expect(screen.getByRole("radio", { name: "Por fixação" })).toHaveAccessibleDescription(/Só vale para preço a fixar\./);
  });
});

describe("Cadastrar contrato: the numbers", () => {
  it("refuses days that are too large and asks for them when empty", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await toPayment();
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
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await toPayment();
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    const until = screen.getByRole("textbox", { name: "Até" });
    await userEvent.clear(until);
    await userEvent.type(until, "01012000");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("A data final não pode ser antes da inicial.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: STEP_NAMES.delivery })).toBeInTheDocument();
    expect(bodies).toHaveLength(0);
  });

  it("refuses a quantity and a price that the browser cannot keep exact", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "99999999999999999999");
    await userEvent.tab();
    expect(await screen.findByText("Quantidade grande demais. Confira o número.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("textbox", { name: "Preço por saca" }));
    await userEvent.paste("99999999999999999999");
    await userEvent.tab();
    expect(await screen.findByText("Informe um valor de até R$ 100.000.000.000,00.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(screen.getByRole("heading", { level: 2, name: STEP_NAMES.price })).toBeInTheDocument();
  });

  it("sends the grams of a quantity typed in kilos", async () => {
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await userEvent.click(screen.getByRole("combobox", { name: /unidade/i }));
    await userEvent.click(await screen.findByRole("option", { name: "kg" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "120000");
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6000");
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ quantity: sacks(2_000), price_per_sack: 6_000, payment_modality: "on_delivery" });
    expect(bodies[0]).not.toHaveProperty("payment_term_days");
    expect(bodies[0]).not.toHaveProperty("payment_due_on");
    expect(bodies[0]).not.toHaveProperty("premium");
    expect(bodies[0]).not.toHaveProperty("brokerage");
    expect(bodies[0]).not.toHaveProperty("quality_items");
  });

  it("goes on with Enter from the days field and sends only the days", async () => {
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "500");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Por fixação" }));
    const days = screen.getByRole("textbox", { name: "Dias" });
    await userEvent.clear(days);
    await userEvent.type(days, "7{Enter}");
    await stepHeading(STEP_NAMES.barter);
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await stepHeading(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ pricing: "to_be_fixed", payment_modality: "on_fixation", payment_term_days: 7 });
    expect(bodies[0]).not.toHaveProperty("price_per_sack");
  });
});

describe("Cadastrar contrato: what the API refuses", () => {
  async function submitRefused(status: number, code: string, message: string, field?: string) {
    setupContractForm();
    server.use(
      http.post("/contracts", ({ response }) => response(status as 422).json(errorBody(code, message, field) as never)),
    );
    renderPage(<ContractCreatePage />);
    await toPayment();
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
  }

  it("goes back to the payment with an invalid modality under it", async () => {
    await submitRefused(422, "invalid", "Esta modalidade não vale para este preço.", "payment_modality");
    await stepHeading(STEP_NAMES.payment);
    expect(await screen.findByText("Esta modalidade não vale para este preço.")).toBeInTheDocument();
  });

  it("goes back to the first step with a product that is not grain", async () => {
    await submitRefused(422, "product_not_grain", "Escolha um produto do tipo grão.");
    await stepHeading(STEP_NAMES.about);
    expect(await screen.findByText("Escolha um produto do tipo grão.")).toBeInTheDocument();
  });

  it("shows a missing record in an alert at the top of the step", async () => {
    await submitRefused(404, "not_found", "Registro não encontrado.");
    const alerts = await screen.findAllByRole("alert");
    expect(alerts.some((alert) => alert.textContent?.includes("Registro não encontrado."))).toBe(true);
    expect(screen.getByRole("heading", { level: 2, name: STEP_NAMES.purchaseExtras })).toBeInTheDocument();
  });

  it("puts a commission refused by the API under the commission", async () => {
    setupContractForm();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(422).json(errorBody("invalid", "Informe a comissão do corretor.", "rate")),
      ),
    );
    renderPage(<ContractCreatePage />);
    await toPayment();
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    await userEvent.click(screen.getByRole("button", { name: "Corretor (opcional)" }));
    await choose(/^Corretor/, "Vinicius");
    await userEvent.type(screen.getByRole("textbox", { name: /Comissão por saca/ }), "10");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect(await screen.findByText("Informe a comissão do corretor.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Comissão por saca/ })).toHaveAttribute("aria-invalid", "true");
  });

  it("toasts a lost connection and keeps what was typed", async () => {
    const error = vi.spyOn(notify, "error");
    setupContractForm();
    server.use(http.post("/contracts", () => Response.error()));
    renderPage(<ContractCreatePage />);
    await toPayment();
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(router.push).not.toHaveBeenCalled();
    for (const name of [STEP_NAMES.delivery, STEP_NAMES.payment, STEP_NAMES.price]) {
      await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
      await stepHeading(name);
    }
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue("500,00");
  });
});

describe("Editar contrato: what the API refuses", () => {
  function editSetup(contract: ReturnType<typeof aContract>) {
    setupContractForm();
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
    setupContractForm();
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
    expect(screen.getByText("sem número")).toBeInTheDocument();
  });
});
