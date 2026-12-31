import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aHarvest, aPartner, aProduct, aStockBalance } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";

import { renderPage } from "../test/helpers";
import {
  chooseProduct,
  continueStep,
  freezeClock,
  joao,
  newHarvest,
  oldHarvest,
  quantityBox,
  serveMovementForm,
  soja,
  stepHeading,
  type FormHarness,
} from "../test/movement-form-harness";
import { MovementFormPage } from "./movement-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const PRODUCT_STEP = "Produto e quantidade";
const DESTINATION_STEP = "Para onde";
const CORRECTION = "Correção de dono ou safra";
const maria = aPartner({ id: "pm", name: "Maria de Souza" });

function missingOfJoao(harvest: "h1" | "h2") {
  return `?tipo=transfer&produto=p1&destino=pj&safra=${harvest}&quantidade=1800000`;
}

let harness: FormHarness;

async function chooseTransfer(name: string) {
  await userEvent.click(await screen.findByRole("radio", { name }));
  await continueStep(PRODUCT_STEP);
}

function picker(side: "De" | "Para", name: "Dono" | "Safra") {
  return within(screen.getByRole("group", { name: side })).getByRole("combobox", { name });
}

async function takeFrom(owner: string | RegExp) {
  await userEvent.click(picker("De", "Dono"));
  await userEvent.click(await screen.findByRole("option", { name: owner }));
}

async function register() {
  await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
  await waitFor(() => expect(harness.sent).toHaveLength(1));
}

describe("MovementFormPage opened to cover a balance below zero", () => {
  beforeEach(() => {
    resetNavigation();
    harness = serveMovementForm({ partners: [joao, maria] });
    freezeClock();
  });

  afterEach(() => vi.useRealTimers());

  it("corrects to that balance, and asks whose stock covers it", async () => {
    renderPage(<MovementFormPage />, { searchParams: missingOfJoao("h1") });

    await chooseTransfer(CORRECTION);
    expect(picker("De", "Dono")).toHaveTextContent("Escolha o parceiro");
    expect(quantityBox()).toHaveValue("1800");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    expect(await screen.findByText("Escolha de quem é o estoque.")).toBeInTheDocument();

    await takeFrom(/Maria de Souza/);
    await waitFor(() => expect(picker("De", "Safra")).toHaveTextContent("Soja 2025/26"));
    await continueStep(DESTINATION_STEP);
    await waitFor(() => expect(picker("Para", "Dono")).toHaveTextContent("João da Silva"));
    expect(picker("Para", "Safra")).toHaveTextContent("Soja 2025/26");
    await register();

    expect(harness.sent[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "correction",
      lines: [
        { product_id: "p1", owner_id: "pm", harvest_id: "h1", quantity: 1_800_000 },
        { product_id: "p1", owner_id: "pj", harvest_id: "h1", quantity: 1_800_000 },
      ],
    });
  });

  it("sells from the company's stock in the harvest of that balance", async () => {
    renderPage(<MovementFormPage />, { searchParams: missingOfJoao("h2") });

    await chooseTransfer("Venda");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2026/27"));
    await continueStep(DESTINATION_STEP);
    await waitFor(() => expect(picker("Para", "Dono")).toHaveTextContent("João da Silva"));
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6500");
    await register();

    expect(harness.sent[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "sale",
      price_per_sack: 6_500,
      lines: [
        { product_id: "p1", owner_id: null, harvest_id: "h2", quantity: 1_800_000 },
        { product_id: "p1", owner_id: "pj", harvest_id: "h2", quantity: 1_800_000 },
      ],
    });
  });

  it("covers the company's own balance with a correction, and never makes the company the buyer", async () => {
    const missingOfCompany = "?tipo=transfer&produto=p1&destino=companhia&safra=sem-safra&quantidade=300000";
    const { unmount } = renderPage(<MovementFormPage />, { searchParams: missingOfCompany });
    await chooseTransfer("Venda");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await continueStep(DESTINATION_STEP);
    expect(picker("Para", "Dono")).toHaveTextContent("Escolha o parceiro");
    unmount();

    renderPage(<MovementFormPage />, { searchParams: missingOfCompany });
    await chooseTransfer(CORRECTION);
    await takeFrom("Estoque da companhia");
    await waitFor(() => expect(picker("De", "Safra")).toHaveTextContent("Soja 2025/26"));
    await continueStep(DESTINATION_STEP);
    expect(picker("Para", "Dono")).toHaveTextContent("Estoque da companhia");
    expect(picker("Para", "Safra")).toHaveTextContent("Sem safra");
    await register();

    expect(harness.sent[0]).toMatchObject({
      transfer_purpose: "correction",
      lines: [
        { owner_id: null, harvest_id: "h1", quantity: 300_000 },
        { owner_id: null, harvest_id: null, quantity: 300_000 },
      ],
    });
  });

  it("leaves that balance's harvest behind when the product changes", async () => {
    const milho = aProduct({ id: "p2", name: "Milho", subcategory: "corn" });
    const milhoHarvest = aHarvest({ ...newHarvest, id: "h3", name: "Milho 2026", crop: "corn" });
    harness = serveMovementForm({
      products: [soja, milho],
      harvests: [newHarvest, oldHarvest, milhoHarvest],
      partners: [joao, maria],
      balances: () => [aStockBalance({ product_id: "p2", harvest_id: "h3", harvest_name: "Milho 2026" })],
    });
    renderPage(<MovementFormPage />, { searchParams: missingOfJoao("h1") });

    await chooseTransfer(CORRECTION);
    await chooseProduct(/^Milho/);
    await takeFrom(/Maria de Souza/);
    await waitFor(() => expect(picker("De", "Safra")).toHaveTextContent("Milho 2026"));
    await continueStep(DESTINATION_STEP);

    await waitFor(() => expect(picker("Para", "Safra")).toHaveTextContent("Milho 2026"));
  });

  it("fills nothing of the first transfer in another one", async () => {
    renderPage(<MovementFormPage />, { searchParams: missingOfJoao("h1") });
    await chooseTransfer("Venda");
    await continueStep(DESTINATION_STEP);
    await waitFor(() => expect(picker("Para", "Dono")).toHaveTextContent("João da Silva"));
    await userEvent.type(screen.getByRole("textbox", { name: "Preço por saca" }), "6500");
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outro" })[0]);
    await stepHeading("Tipo");

    await chooseTransfer("Venda");
    expect(quantityBox()).toHaveValue("");
    await chooseProduct(/^Diesel S10/);
    await userEvent.type(quantityBox(), "10");
    await continueStep(DESTINATION_STEP);
    expect(picker("Para", "Dono")).toHaveTextContent("Escolha o parceiro");
  });

  it.each([
    ["-1800000", "Informe a quantidade."],
    ["1e5", "Informe a quantidade."],
    ["12,5", "Informe a quantidade."],
    ["99999999999999999999", "Informe a quantidade."],
    ["0", "A quantidade deve ser maior que zero."],
  ])("never sends the quantity %s written in the address", async (quantity, message) => {
    renderPage(<MovementFormPage />, { searchParams: `?tipo=transfer&produto=p1&destino=pj&safra=h1&quantidade=${quantity}` });

    await chooseTransfer("Venda");
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));

    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.queryByRole("heading", { level: 2, name: DESTINATION_STEP })).toBeNull();
  });
});
