import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { StockBalance } from "@/lib/records/stock-balances";
import { aCompany, aHarvest, aPartner, aProduct, aStockBalance } from "@/test/factories";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import {
  chooseKind,
  chooseProduct,
  continueStep,
  diesel,
  dieselBalance,
  freezeClock,
  grainBalances,
  joao,
  newHarvest,
  oldHarvest,
  quantityBox,
  serveMovementForm,
  sister,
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
const FREE = "Transferência sem cobrança";
const NO_LONGER_NEGATIVE = "O saldo de quem recebe já não está negativo. Confira antes de registrar.";
const maria = aPartner({ id: "pm", name: "Maria de Souza" });
const milho = aProduct({ id: "p2", name: "Milho", subcategory: "corn" });
const milhoHarvest = aHarvest({ ...newHarvest, id: "h3", name: "Milho 2026", crop: "corn" });
const milhoBalance = aStockBalance({ product_id: "p2", harvest_id: "h3", harvest_name: "Milho 2026" });

const missingIn = (harvest_id: string) =>
  aStockBalance({
    product_id: "p1",
    owner_id: "pj",
    owner_name: joao.name,
    harvest_id,
    quantity: -1_800_000,
    negative: true,
  });

let ofJoao: StockBalance[];

function balances(query: URLSearchParams): StockBalance[] {
  if (query.get("product_id") === "p2") return [milhoBalance];
  if (query.get("owner_id") === "pj") return ofJoao;
  return query.get("product_id") === "d1" ? [dieselBalance] : grainBalances;
}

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

async function backToKind() {
  await userEvent.click(screen.getByRole("button", { name: "Voltar" }));
  await stepHeading("Tipo");
}

async function register() {
  await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
  await waitFor(() => expect(harness.sent).toHaveLength(1));
}

describe("MovementFormPage opened to cover a balance below zero", () => {
  beforeEach(() => {
    resetNavigation();
    ofJoao = [missingIn("h1"), missingIn("h2")];
    harness = serveMovementForm({
      products: [diesel, soja, milho],
      harvests: [newHarvest, oldHarvest, milhoHarvest],
      partners: [joao, maria],
      companies: [aCompany(), sister],
      balances,
    });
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
    expect(screen.queryByText(NO_LONGER_NEGATIVE)).not.toBeInTheDocument();
    ofJoao = [];
    await register();

    expect(harness.sent[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "correction",
      lines: [
        { product_id: "p1", owner_id: "pm", harvest_id: "h1", quantity: 1_800_000 },
        { product_id: "p1", owner_id: "pj", harvest_id: "h1", quantity: 1_800_000 },
      ],
    });
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/estoque/movimentos"));
    expect(screen.queryByText(NO_LONGER_NEGATIVE)).not.toBeInTheDocument();
  });

  it("asks for the reason in sight, before sending, when the company's stock covers a partner", async () => {
    renderPage(<MovementFormPage />, { searchParams: missingOfJoao("h1") });

    await chooseTransfer(CORRECTION);
    await takeFrom("Estoque da companhia");
    await waitFor(() => expect(picker("De", "Safra")).toHaveTextContent("Soja 2025/26"));
    await continueStep(DESTINATION_STEP);
    await waitFor(() => expect(picker("Para", "Dono")).toHaveTextContent("João da Silva"));
    await userEvent.click(screen.getByRole("button", { name: "Registrar transferência" }));
    expect(await screen.findByText("Informe o motivo.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Motivo" })).toHaveFocus());
    expect(harness.sent).toHaveLength(0);

    await userEvent.type(screen.getByRole("textbox", { name: "Motivo" }), "Lançado no dono errado");
    await register();

    expect(harness.sent[0]).toEqual({
      kind: "transfer",
      transfer_purpose: "correction",
      reason: "Lançado no dono errado",
      lines: [
        { product_id: "p1", owner_id: null, harvest_id: "h1", quantity: 1_800_000 },
        { product_id: "p1", owner_id: "pj", harvest_id: "h1", quantity: 1_800_000 },
      ],
    });
  });

  it.each([CORRECTION, "Venda"])("warns in %s that the balance was covered meanwhile", async (type) => {
    ofJoao = [missingIn("h2")];
    renderPage(<MovementFormPage />, { searchParams: missingOfJoao("h1") });

    await chooseTransfer(type);
    if (type === CORRECTION) await takeFrom("Estoque da companhia");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
    await continueStep(DESTINATION_STEP);
    expect(await screen.findByText(NO_LONGER_NEGATIVE)).toBeInTheDocument();

    await userEvent.click(picker("Para", "Dono"));
    await userEvent.click(await screen.findByRole("option", { name: /Maria de Souza/ }));
    await waitFor(() => expect(screen.queryByText(NO_LONGER_NEGATIVE)).not.toBeInTheDocument());
  });

  it("tells who isn't the owner, before sending, that only a sale covers a partner's balance", async () => {
    renderPage(<MovementFormPage />, {
      searchParams: missingOfJoao("h1"),
      membership: restrictedTo("movement:create", "product:read", "harvest:read", "partner:read", "stock_balance:read"),
    });

    await userEvent.click(await screen.findByRole("radio", { name: FREE }));
    expect(await screen.findByText(/^Só o dono pode lançar entrada em saldo negativo de parceiro\./)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Venda" }));
    await waitFor(() => expect(screen.queryByText(/^Só o dono pode lançar/)).not.toBeInTheDocument());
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
    expect(quantityBox()).toHaveValue("");
    await userEvent.type(quantityBox(), "10");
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

  it.each([CORRECTION, FREE, "Venda"])("leaves the whole balance behind when the product changes in %s", async (type) => {
    renderPage(<MovementFormPage />, { searchParams: missingOfJoao("h1") });

    await chooseTransfer(type);
    expect(quantityBox()).toHaveValue("1800");
    await chooseProduct(/^Milho/);
    expect(quantityBox()).toHaveValue("");
    if (type !== "Venda") await takeFrom(/Maria de Souza/);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Milho 2026"));
    await userEvent.type(quantityBox(), "10");
    await continueStep(DESTINATION_STEP);

    expect(picker("Para", "Dono")).toHaveTextContent("Escolha o parceiro");
    if (type === CORRECTION) {
      await waitFor(() => expect(picker("Para", "Safra")).toHaveTextContent("Milho 2026"));
    }
  });

  it("fills the quantity only in the types that receive that balance", async () => {
    renderPage(<MovementFormPage />, { searchParams: missingOfJoao("h1") });

    await chooseTransfer("Venda");
    expect(quantityBox()).toHaveValue("1800");
    await backToKind();
    await chooseTransfer("Para outra companhia");
    expect(quantityBox()).toHaveValue("");
    await backToKind();
    await chooseTransfer(CORRECTION);
    expect(quantityBox()).toHaveValue("1800");
    await backToKind();
    await chooseKind("Saída");
    await continueStep(PRODUCT_STEP);
    expect(quantityBox()).toHaveValue("");
  });

  it("keeps a quantity typed by hand, whatever the type and the product", async () => {
    renderPage(<MovementFormPage />, { searchParams: missingOfJoao("h1") });

    await chooseTransfer("Venda");
    await userEvent.clear(quantityBox());
    await userEvent.type(quantityBox(), "950");
    await backToKind();
    await chooseTransfer("Para outra companhia");
    expect(quantityBox()).toHaveValue("950");
    await chooseProduct(/^Milho/);
    expect(quantityBox()).toHaveValue("950");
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
