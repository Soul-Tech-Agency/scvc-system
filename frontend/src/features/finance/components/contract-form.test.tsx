import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { BUYER_ID, CONTRACT_ID, HARVEST_ID, SOY_ID, sacks } from "../test/factories";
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
import { renderPage } from "../test/helpers";
import { ContractCreatePage } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => resetNavigation());

describe("ContractCreatePage, in steps", () => {
  it("registers a sale contract a fixar paid by fixation, leaving the suggested number to the API", async () => {
    const success = vi.spyOn(notify, "success");
    const { bodies, suggestions } = setupContractForm();
    renderPage(<ContractCreatePage />);

    await fillAbout("Venda");
    const number = screen.getByRole("textbox", { name: /Número do contrato/ });
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    expect(number).toHaveAccessibleDescription(
      "Sugerido pelo sistema. Você pode trocar, por exemplo pelo número do comprador.",
    );
    expect(suggestions.queries.at(-1)?.get("kind")).toBe("sale");
    expect(screen.getByText("Sugerida")).toBeInTheDocument();

    await continueTo(STEP_NAMES.price);
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "10000");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    expect(screen.queryByRole("textbox", { name: /Preço por saca/ })).not.toBeInTheDocument();

    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Por fixação" }));
    const days = screen.getByRole("textbox", { name: "Dias" });
    expect(days).toHaveValue("0");
    await userEvent.clear(days);
    await userEvent.type(days, "10");
    await waitFor(() =>
      expect(screen.getAllByText("Cada fixação gera uma cobrança, 10 dias depois dela.")[0]).toBeInTheDocument(),
    );

    await continueTo(STEP_NAMES.delivery);
    expect(screen.getByRole("textbox", { name: "Até" })).toHaveValue(CURRENT_HARVEST.ends_on.split("-").reverse().join("/"));
    await continueTo(STEP_NAMES.saleExtras);
    expect(screen.getByText("Estes dados são opcionais. Continue se não tiver agora.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      kind: "sale",
      partner_id: BUYER_ID,
      product_id: SOY_ID,
      harvest_id: HARVEST_ID,
      quantity: sacks(10_000),
      pricing: "to_be_fixed",
      payment_modality: "on_fixation",
      payment_term_days: 10,
      delivery_from: TODAY,
      delivery_until: CURRENT_HARVEST.ends_on,
    });
    expect(success).toHaveBeenCalledWith("Contrato 005/2026 cadastrado.");
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`);
  });

  it("sends a number the person typed and replaces an untouched suggestion when the kind changes", async () => {
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    const number = screen.getByRole("textbox", { name: /Número do contrato/ });
    await waitFor(() => expect(number).toHaveValue("004/2026"));
    await userEvent.click(screen.getByRole("radio", { name: "Compra" }));
    await waitFor(() => expect(number).toHaveValue("012/2026"));

    await userEvent.clear(number);
    await userEvent.type(number, "CT-7781");
    expect(number).toHaveAccessibleDescription("Você pode trocar, por exemplo pelo número do comprador.");
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    expect(number).toHaveValue("CT-7781");

    await choose("Comprador", "Empresa B");
    await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ kind: "sale", number: "CT-7781" });
  });

  it("goes back to the first step with a number already used", async () => {
    setupContractForm();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(409).json(errorBody("contract_number_in_use", "Já existe um contrato de venda com o número 004/2026.")),
      ),
    );
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await stepHeading(STEP_NAMES.about);
    expect(await screen.findByText("Já existe um contrato de venda com o número 004/2026.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: /Número do contrato/ })).toHaveFocus());
  });

  it("says when the next number could not be read, and the field stays empty", async () => {
    setupContractForm({ numbers: {} });
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    expect(
      await screen.findByText("Não foi possível buscar o próximo número. Deixe em branco: o sistema escolhe ao salvar."),
    ).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: /Número do contrato/ })).toHaveValue("");
  });

  it("checks each step before going on", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await stepHeading(STEP_NAMES.about);
    expect(screen.getByRole("combobox", { name: "Safra" })).toBeDisabled();
    expect(screen.getByText("Escolha o produto primeiro.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Escolha o tipo de contrato.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o parceiro.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByText("Escolha a safra do contrato.")).toBeInTheDocument();

    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Informe a quantidade.")).toBeInTheDocument();
    expect(screen.getByText("Informe o preço por saca.")).toBeInTheDocument();
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Escolha como será o pagamento.")).toBeInTheDocument();
  });

  it("keeps the price and the payment consistent", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "100");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    expect(screen.getByRole("textbox", { name: /Adicional sobre a lousa/ })).toHaveValue("0,00");
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Por fixação" }));
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await stepHeading(STEP_NAMES.price);
    await userEvent.click(screen.getByRole("radio", { name: "Preço fixo" }));
    expect(screen.getByText("A modalidade «Por fixação» só vale para preço a fixar. Escolha outra.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6000");
    await continueTo(STEP_NAMES.payment);
    expect(screen.getByRole("radio", { name: "Por fixação" })).toBeDisabled();
    expect(screen.getByRole("radio", { name: "Por fixação" })).not.toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: "A prazo" }));
    await userEvent.click(screen.getByRole("radio", { name: "Numa data fixa" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Data de vencimento" }), "10052026");
    await waitFor(() => expect(screen.getAllByText("Cada compra é paga em 10/05/2026.")[0]).toBeInTheDocument());
    expect(
      screen.getByText("Se a data já tiver passado quando a entrega acontecer, a conta vence no dia da entrega."),
    ).toBeInTheDocument();
  });

  it("puts a harvest of another crop under the harvest, on the first step", async () => {
    setupContractForm();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(422).json(errorBody("harvest_crop_mismatch", "A safra não é da cultura do produto.")),
      ),
    );
    renderPage(<ContractCreatePage />, {
      searchParams: `?tipo=sale&parceiro=${BUYER_ID}&produto=${SOY_ID}&safra=${HARVEST_ID}`,
    });
    await stepHeading(STEP_NAMES.price);
    await fillFixedPrice("100", "6500");
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await userEvent.type(screen.getByRole("textbox", { name: "Até" }), "30042099");
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await stepHeading(STEP_NAMES.about);
    expect(await screen.findByText("A safra não é da cultura do produto.")).toBeInTheDocument();
    expect(screen.getByText("Escolha uma safra de Soja.")).toBeInTheDocument();
  });

  it("says when the member may not read partners and keeps the button disabled", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />, { membership: restrictedTo("contract:create", "product:read", "harvest:read") });
    await stepHeading(STEP_NAMES.about);
    expect(screen.getAllByText("Você não tem permissão para ver os parceiros.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Continuar" })).toBeDisabled();
  });
});

describe("ContractCreatePage, the broker", () => {
  async function openBroker() {
    await userEvent.click(screen.getByRole("button", { name: "Corretor (opcional)" }));
    await choose(/^Corretor/, "Vinicius");
  }

  it("sends the broker with a commission per saca and a date, told in a sentence", async () => {
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await openBroker();
    expect(screen.getByRole("radio", { name: "Por saca" })).toBeChecked();
    await userEvent.type(screen.getByRole("textbox", { name: /Comissão por saca/ }), "10");
    await userEvent.type(screen.getByRole("textbox", { name: /Data de pagamento ao corretor/ }), "30062026");
    await waitFor(() =>
      expect(
        screen.getAllByText("O corretor Vinicius ganha R$ 0,10 por saca de cada venda. A companhia paga em 30/06/2026.")[0],
      ).toBeInTheDocument(),
    );
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.brokerage).toEqual({
      broker_id: expect.any(String),
      rate: { kind: "per_sack", value: 10 },
      due_on: "2026-06-30",
    });
  });

  it("asks the commission of a chosen broker and sends a percentage without a date", async () => {
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    expect(screen.queryByRole("group", { name: "Padrão de classificação" })).not.toBeInTheDocument();
    await openBroker();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect(await screen.findByText("Informe a comissão do corretor.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);

    await userEvent.click(screen.getByRole("radio", { name: "Percentual" }));
    await userEvent.type(screen.getByRole("textbox", { name: /Percentual da comissão/ }), "0,5");
    await waitFor(() =>
      expect(
        screen.getAllByText(
          "O corretor Vinicius ganha 0,50% do valor de cada compra. Ainda não há data de pagamento: as comissões ficam a pagar, sem data.",
        )[0],
      ).toBeInTheDocument(),
    );
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.brokerage).toEqual({ broker_id: expect.any(String), rate: { kind: "percentage", value: "0.50" } });
    expect(bodies[0]).not.toHaveProperty("quality_items");
  });

  it("tells a fixed commission and clears the group with the broker", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await openBroker();
    await userEvent.click(screen.getByRole("radio", { name: "Valor fixo" }));
    await userEvent.type(screen.getByRole("textbox", { name: /Valor da comissão/ }), "50000");
    await waitFor(() =>
      expect(
        screen.getAllByText(
          "O corretor Vinicius ganha R$ 500,00 por este contrato. Ainda não há data de pagamento: a comissão fica a pagar, sem data.",
        )[0],
      ).toBeInTheDocument(),
    );
    await userEvent.click(screen.getByRole("button", { name: "Limpar corretor" }));
    expect(screen.queryByRole("textbox", { name: /Valor da comissão/ })).not.toBeInTheDocument();
    expect(screen.getByText("Campos do corretor ocultos")).toBeInTheDocument();
  });
});

describe("ContractCreatePage, the classification standard", () => {
  it("starts from the product's standard and sends nothing while untouched", async () => {
    const { aQualityStandard } = await import("../test/factories");
    const { bodies } = setupContractForm({ standards: [aQualityStandard({ product_id: SOY_ID })] });
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    const group = await screen.findByRole("group", { name: "Padrão de classificação" });
    expect(within(group).getByText("Padrão da companhia aplicado. Você pode mudar só neste contrato.")).toBeInTheDocument();
    expect(within(group).getByRole("textbox", { name: "Nome do item 1" })).toHaveValue("Umidade");
    expect(within(group).getByRole("textbox", { name: "Limite do item 1" })).toHaveValue("14,00");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("quality_items");
  });

  it("sends the whole list once the person changes it", async () => {
    const { aQualityStandard } = await import("../test/factories");
    const { bodies } = setupContractForm({ standards: [aQualityStandard({ product_id: SOY_ID })] });
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    const limit = await screen.findByRole("textbox", { name: "Limite do item 1" });
    await userEvent.clear(limit);
    await userEvent.type(limit, "13");
    expect(screen.getByRole("button", { name: "Voltar ao padrão da companhia" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover o item 2" }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.quality_items).toEqual([
      { name: "Umidade", limit: { kind: "maximum", value: "13.00", unit: "percent" } },
    ]);
  });

  it("explains a product with no standard and a member who cannot read the standards", async () => {
    setupContractForm();
    const first = renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    expect(
      await screen.findByText("Este produto não tem padrão da companhia. Você pode digitar os itens deste contrato."),
    ).toBeInTheDocument();
    first.unmount();

    renderPage(<ContractCreatePage />, {
      membership: restrictedTo("contract:create", "partner:read", "product:read", "harvest:read"),
    });
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice();
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    expect(
      screen.getByText(
        "Você não tem permissão para ver o padrão da companhia. Se o produto tiver um, o contrato começa com ele.",
      ),
    ).toBeInTheDocument();
  });
});
