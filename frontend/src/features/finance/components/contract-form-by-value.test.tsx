import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { Contract } from "../api/contracts";
import {
  CURRENT_HARVEST,
  STEP_NAMES,
  TODAY,
  choose,
  continueTo,
  fillAbout,
  setupContractForm,
  stepHeading,
} from "../test/contract-form";
import {
  BUYER_ID,
  CONTRACT_ID,
  HARVEST_ID,
  INPUT_PURCHASE_ID,
  SOY_ID,
  aContractByValue,
  aSaleContract,
  sacks,
} from "../test/factories";
import { farmCompany, renderPage, serveContract } from "../test/helpers";
import { ContractCreatePage, ContractEditPage } from "./contract-form";

const offered = vi.hoisted((): { value: boolean | null } => ({ value: null }));

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("../lib/contracts-by-value", async (importOriginal) => {
  const original = await importOriginal<typeof import("../lib/contracts-by-value")>();
  return {
    ...original,
    get CONTRACTS_BY_VALUE_OFFERED() {
      return offered.value ?? original.CONTRACTS_BY_VALUE_OFFERED;
    },
  };
});

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => {
  offered.value = null;
  resetNavigation();
});

const valueField = () => screen.getByRole("textbox", { name: "Valor do contrato" });

async function chooseValue(value = "10000000") {
  await userEvent.click(screen.getByRole("radio", { name: "Valor em reais" }));
  await userEvent.type(valueField(), value);
}

function editSetup(contract: Contract) {
  setupContractForm();
  serveContract(() => contract);
  const patches: Record<string, unknown>[] = [];
  server.use(
    http.patch("/contracts/{id}", async ({ request, response }) => {
      patches.push((await request.json()) as Record<string, unknown>);
      return response(200).json({ data: contract });
    }),
  );
  return patches;
}

describe("ContractCreatePage by value", () => {
  it("registers a sale at the lousa of the day with an extra, and no quantity (AC-1, AC-3, AC-7)", async () => {
    const { bodies } = setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    expect(screen.getByRole("radio", { name: "Quantidade de sacas" })).toBeChecked();
    await chooseValue();

    expect(screen.queryByRole("textbox", { name: "Quantidade" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "A fixar" })).not.toBeInTheDocument();
    expect(screen.getByRole("radio", { name: "Lousa do dia" })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: "Preço fixo" })).not.toBeChecked();
    await userEvent.click(screen.getByRole("radio", { name: "Lousa do dia" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Adicional por saca" }), "200");

    await continueTo(STEP_NAMES.payment);
    expect(screen.queryByRole("radio", { name: "Por fixação" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    expect(
      screen.getAllByText("Cada venda usa a lousa do dia mais R$ 2,00 por saca e é cobrada no dia dela.")[0],
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await stepHeading(STEP_NAMES.delivery);
    expect(screen.queryByText(STEP_NAMES.barter)).not.toBeInTheDocument();
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));

    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toEqual({
      kind: "sale",
      partner_id: BUYER_ID,
      product_id: SOY_ID,
      harvest_id: HARVEST_ID,
      agreed_value: 10_000_000,
      pricing: "board_price",
      premium: 200,
      payment_modality: "on_delivery",
      delivery_from: TODAY,
      delivery_until: CURRENT_HARVEST.ends_on,
    });
  });

  it("asks for the value and the price of each load, and keeps what was typed on a switch", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "500");
    await userEvent.click(screen.getByRole("radio", { name: "Valor em reais" }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect((await screen.findAllByText("Informe o valor do contrato."))[0]).toBeInTheDocument();
    expect(screen.getAllByText("Escolha o preço de cada carga.")[0]).toBeInTheDocument();

    await userEvent.type(valueField(), "10000000");
    await userEvent.click(screen.getByRole("radio", { name: "Quantidade de sacas" }));
    expect(screen.getByRole("textbox", { name: "Quantidade" })).not.toHaveValue("");
    await userEvent.click(screen.getByRole("radio", { name: "Valor em reais" }));
    expect(valueField()).toHaveValue("100.000,00");
  });

  it("shows the API's refusal while contracts by value are closed, and keeps what was typed (AC-19)", async () => {
    setupContractForm();
    const message = "Contrato por valor ainda não pode ser registrado nem alterado.";
    server.use(
      http.post("/contracts", ({ response }) => response(422).json(errorBody("contract_by_value_unavailable", message))),
    );
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    await chooseValue();
    await userEvent.click(screen.getByRole("radio", { name: "Preço fixo" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "11800");
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.purchaseExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect((await screen.findByText(message)).closest("[role='alert']")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Cadastrar contrato" })).toBeEnabled();
  });

  it("has only the fixed price on a farm (AC-7a)", async () => {
    setupContractForm();
    renderPage(<ContractCreatePage />, { company: farmCompany });
    await stepHeading(STEP_NAMES.about);
    await choose("Comprador", "Empresa B");
    await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await continueTo(STEP_NAMES.price);
    await chooseValue();
    expect(screen.getByText("Preço de cada carga: preço fixo.")).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Lousa do dia" })).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Preço por saca" })).toBeInTheDocument();
  });

  it("does not offer the choice while it is off", async () => {
    offered.value = false;
    setupContractForm();
    renderPage(<ContractCreatePage />);
    await fillAbout("Compra");
    await continueTo(STEP_NAMES.price);
    expect(screen.queryByRole("radio", { name: "Valor em reais" })).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Quantidade" })).toBeInTheDocument();
  });
});

describe("ContractEditPage by value", () => {
  it("is read-only while contracts by value are off, so it never becomes one of sacas (#149)", async () => {
    offered.value = false;
    const patches = editSetup(aContractByValue({ number: "012/2026" }));
    renderPage(<ContractEditPage id={CONTRACT_ID} />);

    expect(await screen.findByText("Contrato por valor ainda não pode ser registrado nem alterado.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    expect(patches).toEqual([]);
  });

  it("locks the mode after the first load and sends only the new value (AC-11)", async () => {
    const patches = editSetup(aContractByValue({ number: "012/2026" }));
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    await screen.findByRole("button", { name: "Salvar" });
    expect(screen.queryByRole("radio", { name: "Quantidade de sacas" })).not.toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "Lousa do dia" })).not.toBeInTheDocument();
    expect(screen.getAllByText("Já há cargas neste contrato.").length).toBeGreaterThan(0);
    expect(valueField()).toHaveAccessibleDescription(/Pelo menos R\$\s36\.000,00: é o que já foi entregue\./);

    await userEvent.clear(valueField());
    await userEvent.type(valueField(), "3500000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect((await screen.findAllByText("O valor não pode ficar abaixo do que já foi entregue."))[0]).toBeInTheDocument();
    expect(patches).toEqual([]);

    await userEvent.clear(valueField());
    await userEvent.type(valueField(), "12000000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ agreed_value: 12_000_000 }]));
  });

  it("puts the API's lower limit on the value field and keeps what was typed after a 409", async () => {
    editSetup(aContractByValue({ number: "012/2026" }));
    let conflict = false;
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        conflict
          ? response(409).json(errorBody("conflict", "O registro mudou."))
          : response(422).json(errorBody("contract_quantity_below_used", "Valor abaixo do entregue.")),
      ),
    );
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    await screen.findByRole("button", { name: "Salvar" });
    await userEvent.clear(valueField());
    await userEvent.type(valueField(), "4000000");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(valueField()).toBeInvalid());

    conflict = true;
    await userEvent.type(valueField(), "0");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(valueField()).toHaveValue("400.000,00");
  });

  it("takes the troca off when a contract becomes one by value", async () => {
    const patches = editSetup(
      aSaleContract({
        number: "004/2026",
        pricing: "fixed",
        price_per_sack: 11_800,
        payment_modality: "on_delivery",
        payment_term_days: null,
        barter: {
          input_purchases: [
            {
              id: INPUT_PURCHASE_ID,
              purchased_on: "2025-09-10",
              invoice_number: "1234",
              total: 1_180_000,
              payable_open_amount: 1_180_000,
            },
          ],
          value: 1_180_000,
          quantity: sacks(100),
          offset_value: 0,
          remaining_value: 1_180_000,
          remaining_quantity: sacks(100),
        },
      }),
    );
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    await screen.findByRole("button", { name: "Salvar" });
    await userEvent.click(screen.getByRole("radio", { name: "Valor em reais" }));
    expect(await screen.findByText("A troca precisa de contrato por quantidade.")).toBeInTheDocument();
    await userEvent.type(valueField(), "10000000");
    await userEvent.click(screen.getByRole("radio", { name: "Preço fixo" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ agreed_value: 10_000_000, barter: null }]));
  });
});
