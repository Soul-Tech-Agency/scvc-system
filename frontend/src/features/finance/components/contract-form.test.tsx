import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { addDays, todayInBrasilia } from "@/lib/period";
import { aHarvest, aPartner, aProduct, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import { BUYER_ID, CONTRACT_ID, HARVEST_ID, PRODUCER_ID, SOY_ID, aContract, sacks } from "../test/factories";
import { renderPage, serveContract, serveHarvests, servePartners, serveProducts } from "../test/helpers";
import { ContractCreatePage, ContractEditPage, contractChanges, locksOf } from "./contract-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const today = todayInBrasilia();
const current = aHarvest({ id: HARVEST_ID, name: "Soja 2026/27", starts_on: addDays(today, -30), ends_on: addDays(today, 120) });
const old = aHarvest({ id: "h-old", name: "Soja 2024/25", starts_on: "2024-09-01", ends_on: "2025-04-30" });

function plain(text: string | null | undefined): string {
  return (text ?? "").replace(/ /g, " ");
}

function setup() {
  servePartners([
    aPartner({ id: BUYER_ID, name: "Empresa B", types: ["customer"] }),
    aPartner({ id: PRODUCER_ID, name: "Produtor A" }),
  ]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([current, old]);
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

beforeEach(() => resetNavigation());

describe("ContractCreatePage", () => {
  it("registers a sale contract a fixar paid by fixation, with the suggested harvest", async () => {
    const success = vi.spyOn(notify, "success");
    const bodies = setup();
    renderPage(<ContractCreatePage />);

    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await choose("Comprador", "Empresa B");
    await choose("Produto", "Soja");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    expect(screen.getByText("Sugerida")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Até" })).toHaveValue(
      current.ends_on.split("-").reverse().join("/"),
    );
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "10000");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    expect(screen.queryByRole("textbox", { name: /Preço por saca/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: /Adicional/ })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Por fixação" }));
    const days = screen.getByRole("textbox", { name: "Dias" });
    expect(days).toHaveValue("0");
    await waitFor(() =>
      expect(screen.getAllByText("Cada fixação gera uma cobrança, no mesmo dia.")[0]).toBeInTheDocument(),
    );
    await userEvent.clear(days);
    await userEvent.type(days, "10");
    await waitFor(() =>
      expect(screen.getAllByText("Cada fixação gera uma cobrança, 10 dias depois dela.")[0]).toBeInTheDocument(),
    );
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
      delivery_from: today,
      delivery_until: current.ends_on,
    });
    expect(success).toHaveBeenCalledWith("Contrato cadastrado.");
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`);
  });

  it("keeps the price and the payment consistent", async () => {
    setup();
    renderPage(<ContractCreatePage />, { searchParams: `?tipo=purchase&produto=${SOY_ID}&safra=h-old` });

    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2024/25"));
    expect(screen.getByRole("radio", { name: "Compra" })).toBeChecked();
    expect(screen.getByRole("radio", { name: "Por fixação" })).toBeDisabled();
    expect(screen.getByText("Só vale para preço a fixar.")).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    expect(screen.getByRole("textbox", { name: /Adicional sobre a lousa/ })).toHaveValue("0,00");
    expect(screen.getByText("Campo do adicional mostrado")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Por fixação" }));
    await userEvent.click(screen.getByRole("radio", { name: "Preço fixo" }));
    expect(screen.getByRole("radio", { name: "Por fixação" })).not.toBeChecked();
    expect(
      screen.getByText("A modalidade «Por fixação» só vale para preço a fixar. Escolha outra."),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("radio", { name: "A prazo" }));
    expect(screen.getByRole("radio", { name: "Dias depois de cada compra" })).toBeChecked();
    await userEvent.type(screen.getByRole("textbox", { name: "Dias" }), "30");
    await userEvent.click(screen.getByRole("radio", { name: "Numa data fixa" }));
    expect(screen.queryByRole("textbox", { name: "Dias" })).not.toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Data de vencimento" }), "10052026");
    await waitFor(() => expect(screen.getAllByText("Cada compra é paga em 10/05/2026.")[0]).toBeInTheDocument());
    expect(
      screen.getByText("Se a data já tiver passado quando a entrega acontecer, a conta vence no dia da entrega."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    expect(screen.queryByRole("textbox", { name: "Data de vencimento" })).not.toBeInTheDocument();
  });

  it("asks for every field and summarizes the errors", async () => {
    setup();
    renderPage(<ContractCreatePage />);
    expect(screen.getByRole("combobox", { name: "Safra" })).toBeDisabled();
    expect(screen.getByText("Escolha o produto primeiro.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect(await screen.findByText("Corrija os campos marcados para continuar.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o tipo de contrato.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o parceiro.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o produto.")).toBeInTheDocument();
    expect(screen.getByText("Informe a quantidade.")).toBeInTheDocument();
    expect(screen.getByText("Informe o preço por saca.")).toBeInTheDocument();
    expect(screen.getByText("Escolha como será o pagamento.")).toBeInTheDocument();
    expect(screen.getByText("Informe o fim da entrega.")).toBeInTheDocument();
  });

  it("places the API's refusals and keeps the button for missing pickers disabled", async () => {
    setup();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(422).json(errorBody("harvest_crop_mismatch", "A safra não é da cultura do produto.")),
      ),
    );
    renderPage(<ContractCreatePage />, { searchParams: `?tipo=sale&parceiro=${BUYER_ID}&produto=${SOY_ID}&safra=${HARVEST_ID}` });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await userEvent.type(screen.getByRole("textbox", { name: "Quantidade" }), "100");
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6500");
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Até" }), "30042027");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect(await screen.findByText("A safra não é da cultura do produto.")).toBeInTheDocument();
    expect(screen.getByText("Escolha uma safra de Soja.")).toBeInTheDocument();
  });

  it("says when the member may not read partners", () => {
    setup();
    renderPage(<ContractCreatePage />, { membership: restrictedTo("contract:create", "product:read", "harvest:read") });
    expect(screen.getAllByText("Você não tem permissão para ver os parceiros.").length).toBeGreaterThan(0);
    expect(screen.getByRole("button", { name: "Cadastrar contrato" })).toBeDisabled();
  });
});

function editSetup(contract: Contract) {
  setup();
  serveContract(() => contract);
  const patches: unknown[] = [];
  server.use(
    http.patch("/contracts/{id}", async ({ request, response }) => {
      patches.push(await request.json());
      return response(200).json({ data: contract });
    }),
  );
  return patches;
}

describe("ContractEditPage", () => {
  it("locks what a delivery fixed and sends only what changed", async () => {
    const success = vi.spyOn(notify, "success");
    const used = aContract({ delivered: sacks(200) });
    const patches = editSetup(used);
    renderPage(<ContractEditPage id={CONTRACT_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Contrato de compra · Produtor A" })).toBeInTheDocument();
    expect(screen.getByText("Não podem mudar depois do cadastro.")).toBeInTheDocument();
    expect(screen.getAllByText("Já há entregas ou fixações neste contrato.")).toHaveLength(2);
    expect(screen.getByText("Já há entregas, fixações ou ligações neste contrato.")).toBeInTheDocument();
    expect(plain(screen.getByText(/^Pelo menos/).textContent)).toBe("Pelo menos 200,00 sc.");
    expect(
      screen.getAllByText("Vale para as compras e vendas daqui em diante. As que já existem mantêm o vencimento.")[0],
    ).toBeInTheDocument();
    expect(screen.queryByRole("radio", { name: "A fixar" })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(patches).toEqual([]);
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`);

    await userEvent.click(screen.getByRole("radio", { name: "Numa data fixa" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Data de vencimento" }), "10052026");
    await userEvent.type(screen.getByRole("textbox", { name: /Observações/ }), "Nº 15");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() =>
      expect(patches).toEqual([{ payment_term_days: null, payment_due_on: "2026-05-10", notes: "Nº 15" }]),
    );
  });

  it("refuses a quantity below what was used and shows a contract in use", async () => {
    const used = aContract({ covered: sacks(300) });
    editSetup(used);
    server.use(
      http.patch("/contracts/{id}", ({ response }) =>
        response(422).json(errorBody("contract_in_use", "O contrato já tem entregas ou fixações.")),
      ),
    );
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    const quantity = await screen.findByRole("textbox", { name: "Quantidade" });
    await userEvent.clear(quantity);
    await userEvent.type(quantity, "200");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(
      plain((await screen.findByText(/^Use pelo menos/)).textContent),
    ).toBe("Use pelo menos 300,00 sc: é o que já foi entregue, fixado ou ligado.");

    await userEvent.clear(quantity);
    await userEvent.type(quantity, "400");
    await userEvent.click(screen.getByRole("radio", { name: "A fixar" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    const alert = (await screen.findByText(/O contrato já tem entregas ou fixações\./)).closest<HTMLElement>("[role=alert]");
    expect(alert).not.toBeNull();
    expect(within(alert as HTMLElement).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
  });

  it("opens a closed contract read only", async () => {
    editSetup(aContract({ status: "closed", closed_at: "2026-04-02T13:00:00Z" }));
    renderPage(<ContractEditPage id={CONTRACT_ID} />);
    expect(
      await screen.findByText("Este contrato foi encerrado em 02/04/2026. Ele não pode mais ser alterado."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Salvar" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    expect(router.push).toHaveBeenCalledWith(`/comercial/contratos/${CONTRACT_ID}`);
  });

  it("computes the update body against the contract", () => {
    const contract = aContract();
    const values = {
      kind: "purchase" as const,
      partner_id: PRODUCER_ID,
      product_id: SOY_ID,
      harvest_id: "other",
      quantity: contract.quantity,
      pricing: "to_be_fixed" as const,
      price_per_sack: null,
      premium: 0,
      payment_modality: "on_delivery" as const,
      payment_term_days: null,
      payment_due_on: null,
      delivery_from: contract.delivery_from,
      delivery_until: contract.delivery_until,
      notes: null,
    };
    expect(contractChanges(contract, values, locksOf(contract))).toEqual({
      harvest_id: "other",
      pricing: "to_be_fixed",
      price_per_sack: null,
      premium: 0,
      payment_modality: "on_delivery",
      payment_term_days: null,
    });
    expect(contractChanges(contract, values, locksOf({ delivered: 1, fixed: 0, covered: 0 }))).toEqual({
      payment_term_days: null,
    });
  });
});
