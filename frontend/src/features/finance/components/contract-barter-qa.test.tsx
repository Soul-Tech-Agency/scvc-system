import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import {
  BUYER_ID,
  CONTRACT_ID,
  INPUT_PURCHASE_ID,
  SALE_CONTRACT_ID,
  SALE_ID,
  SETTLEMENT_ID,
  TITLE_ID,
  aSaleContract,
  aSettlement,
  aTitle,
  anInputPurchase,
  anInputPurchaseItem,
  sacks,
} from "../test/factories";
import { STEP_NAMES, continueTo, fillAbout, fillFixedPrice, reachExtras, setupContractForm } from "../test/contract-form";
import { giveReason, renderPage, serveContract, serveInputPurchases, serveTitle } from "../test/helpers";
import { ContractCreatePage, ContractEditPage } from "./contract-form";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

beforeEach(() => resetNavigation());

const fertilizer = anInputPurchase({
  id: INPUT_PURCHASE_ID,
  supplier_id: BUYER_ID,
  supplier_name: "Empresa B",
  invoice_number: "1234",
  purchased_on: "2025-09-10",
  total: 12_000_000,
  items: [anInputPurchaseItem({ product_name: "Adubo 04-14-08" })],
});

const barter = {
  input_purchases: [
    {
      id: INPUT_PURCHASE_ID,
      purchased_on: "2025-09-10",
      invoice_number: "1234",
      total: 12_000_000,
      payable_open_amount: 4_800_000,
    },
  ],
  value: 12_000_000,
  quantity: sacks(1_000),
  offset_value: 7_200_000,
  remaining_value: 4_800_000,
  remaining_quantity: sacks(400),
};

function saleContract(delivered: number) {
  return aSaleContract({
    id: SALE_CONTRACT_ID,
    pricing: "fixed",
    price_per_sack: 12_000,
    payment_modality: "on_delivery",
    payment_term_days: null,
    quantity: sacks(1_500),
    delivered,
    barter,
  });
}

function serveEdit(contract: ReturnType<typeof saleContract>) {
  setupContractForm();
  serveContract(() => contract);
  serveInputPurchases(() => []);
  const patches: Record<string, unknown>[] = [];
  server.use(
    http.patch("/contracts/{id}", async ({ request, response }) => {
      patches.push((await request.json()) as Record<string, unknown>);
      return response(200).json({ data: contract });
    }),
  );
  return patches;
}

describe("QA: troca no contrato de compra", () => {
  it("shows the API's refusal of a barter on a purchase contract, and the form stays", async () => {
    setupContractForm();
    server.use(
      http.post("/contracts", ({ response }) =>
        response(422).json(errorBody("invalid", "A troca só vale para contrato de venda.", "barter")),
      ),
    );
    renderPage(<ContractCreatePage />);
    await reachExtras("Compra");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    expect(await screen.findByText("A troca só vale para contrato de venda.")).toBeVisible();
    // The purchase contract never draws the section nor sends a barter.
    expect(screen.queryByRole("heading", { level: 2, name: STEP_NAMES.barter })).not.toBeInTheDocument();
  });
});

describe("QA: contrato com entregas, troca travada", () => {
  it("shows the chosen purchases read-only, explains the lock, floors the quantity, and sends no barter", async () => {
    const patches = serveEdit(saleContract(sacks(600)));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);

    expect(await screen.findByText("Já há entregas neste contrato: a troca não muda mais.")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: /Usar na troca/ })).not.toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Compras de insumos da troca" });
    expect(within(list).getAllByRole("listitem")).toHaveLength(1);
    expect(list).toHaveTextContent("10/09/2025");
    expect(list).toHaveTextContent("NF 1234");
    // the floor is the largest of delivered (600) and the troca (1.000)
    expect((screen.getByText(/^Pelo menos/).textContent ?? "").replace(/\u00a0/g, " ")).toBe("Pelo menos 1.000,00 sc.");

    await userEvent.type(screen.getByRole("textbox", { name: /Observações/ }), "x");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ notes: "x" }]));
  });

  it("without deliveries the troca is editable and emptying it sends barter: null", async () => {
    const patches = serveEdit(saleContract(0));
    renderPage(<ContractEditPage id={SALE_CONTRACT_ID} />);

    const box = await screen.findByRole("checkbox", { name: /Usar na troca a compra de 10\/09\/2025/ });
    expect(box).toBeChecked();
    expect(screen.queryByText("Já há entregas neste contrato: a troca não muda mais.")).not.toBeInTheDocument();
    await userEvent.click(box);
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    await waitFor(() => expect(patches).toEqual([{ barter: null }]));
  });
});

describe("QA: preço a fixar tira a troca", () => {
  it("clears the choice, says so, and shows the fixed-price notice instead of the list", async () => {
    const { bodies } = setupContractForm();
    serveInputPurchases(() => [fertilizer]);
    renderPage(<ContractCreatePage />);
    await fillAbout("Venda");
    await continueTo(STEP_NAMES.price);
    await fillFixedPrice("1500", "12000");
    await continueTo(STEP_NAMES.payment);
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await userEvent.click(await screen.findByRole("checkbox", { name: /10\/09\/2025/ }));

    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
    await userEvent.click(await screen.findByRole("radio", { name: "A fixar" }));
    expect(
      await screen.findByText("A troca precisa de preço fixo no contrato. As compras de insumos foram tiradas da troca."),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await screen.findByRole("heading", { level: 2, name: STEP_NAMES.payment });
    await userEvent.click(screen.getByRole("radio", { name: "Sobre rodas" }));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await screen.findByRole("heading", { level: 2, name: STEP_NAMES.barter });
    expect(screen.getByText("A troca precisa de preço fixo no contrato.")).toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: /Usar na troca/ })).not.toBeInTheDocument();

    await continueTo(STEP_NAMES.delivery);
    await continueTo(STEP_NAMES.saleExtras);
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar contrato" }));
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("barter");
  });
});

describe("QA: estorno da compensação, conflito", () => {
  it("keeps the dialog open with the API's message on a 409 and does not toast success", async () => {
    const success = vi.spyOn(notify, "success");
    const offset = aSettlement({
      id: SETTLEMENT_ID,
      kind: "offset",
      account_id: null,
      account_name: null,
      amount: 7_200_000,
      net: 7_200_000,
      settled_on: "2026-03-12",
      offset: { id: "off-1", contract_id: CONTRACT_ID, sale_id: SALE_ID },
    });
    serveTitle(() => aTitle({ id: TITLE_ID, has_settlements: true, settlements: [offset] }));
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "A venda foi alterada. Atualize a página.")),
      ),
    );
    renderPage(<TitlePage id={TITLE_ID} kind="payable" />);
    await userEvent.click(
      (await screen.findAllByRole("button", { name: "Estornar a compensação de 12/03/2026" }))[0] as HTMLElement,
    );
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compensação de 12/03/2026?" });
    await giveReason();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar compensação" }));
    expect(await within(dialog).findByText("A venda foi alterada. Atualize a página.")).toBeInTheDocument();
    expect(within(dialog).getByRole("button", { name: "Atualizar" })).toBeInTheDocument();
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(success).not.toHaveBeenCalled();
  });
});
