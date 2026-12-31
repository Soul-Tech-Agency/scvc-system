import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { Contract } from "../api/contracts";
import { contractKeys } from "../api/keys";
import {
  CONTRACT_ID,
  HARVEST_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
  aContractByValue,
  aPurchase,
  sacks,
} from "../test/factories";
import {
  answerNote,
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveHarvests,
  servePartners,
  serveProducts,
} from "../test/helpers";
import { PurchaseFormPage } from "./purchase-form";
import { PurchasePriceDialog } from "./purchase-price-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const OTHER_CONTRACT = "01960000-0000-7000-8000-0000000002c9";
const FIELD = "Preço das sacas acima do contrato";
const QUESTION = "Lançar acima do contrato?";
const ABOVE = "Esta compra passa a quantidade do contrato 015 em 6.000 kg (100,00 sc). Confirme para lançar assim.";
const CHANGED = "O que passa do contrato 015 mudou: agora são 24.000 kg (400,00 sc). Confira o total e confirme de novo.";
const ONLY_ABOVE = "O preço desta compra é o do contrato. Só as sacas acima da quantidade dele aceitam outro preço.";
const TWO_PARTS = "300,00 sc a R$ 110,00 (preço do contrato) e 100,00 sc a R$ 120,00 (acima do contrato)";
const ALL_ABOVE = "Ficam 400,00 sc a R$ 120,00 (acima do contrato): total R$ 48.000,00.";

type Refusal = { status: 0 | 409 | 422; code: string; message: string; field?: string; contracts?: Contract[] };

const over: Refusal = { status: 422, code: "allocation_over_contract", message: ABOVE };
const changed: Refusal = {
  status: 409,
  code: "over_contract_changed",
  message: CHANGED,
  field: "over_contract_quantity",
};
const onlyAbove: Refusal = { status: 422, code: "invalid", message: ONLY_ABOVE, field: "price_per_sack" };
const negative: Refusal = {
  status: 422,
  code: "negative_balance_unconfirmed",
  message: "O produtor não tem essa quantidade nesta safra. Se lançar assim, o saldo dele fica negativo.",
};
const lost: Refusal = { status: 0, code: "", message: "" };

function leaving(count: number, overrides: Partial<Contract> = {}): Contract {
  return aContract({
    number: "015",
    partner_name: "João da Silva",
    price_per_sack: 11_000,
    quantity: sacks(1_000),
    delivered: sacks(1_000 - count),
    missing: sacks(count),
    ...overrides,
  });
}

function setup({ contracts = [leaving(300)], refusals = [] as Refusal[] } = {}) {
  const world = { contracts, bodies: [] as Record<string, unknown>[], keys: [] as (string | null)[] };
  servePartners([aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] })]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: `${todayInBrasilia()}T11:00:00Z`, price_per_sack: 12_000 })]);
  serveContracts(() => world.contracts);
  serveContract((id) => world.contracts.find((contract) => contract.id === id) ?? null);
  const record = async (request: Request) => {
    world.bodies.push(JSON.parse(await request.text()));
    world.keys.push(request.headers.get("Idempotency-Key"));
    const refusal = refusals.shift();
    if (!refusal) return null;
    if (refusal.contracts) world.contracts = refusal.contracts;
    if (refusal.status === 0) return HttpResponse.error();
    return Response.json(errorBody(refusal.code, refusal.message, refusal.field), { status: refusal.status });
  };
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      const refused = await record(request);
      if (refused) return response.untyped(refused);
      return response(201).json({ negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
    }),
    http.patch("/purchases/{id}", async ({ request, response }) => {
      const refused = await record(request);
      return refused ? response.untyped(refused) : response(200).json({ data: aPurchase() });
    }),
  );
  return world;
}

function plain(element: Element | null): string {
  return (element?.textContent ?? "").replace(/\u00a0/g, " ");
}

const quantityBox = () => screen.getByRole("textbox", { name: "Quantidade" });
const priceAbove = () => screen.queryByRole("textbox", { name: FIELD });
const summary = () => plain(screen.getByRole("heading", { name: "Resumo" }).closest("section"));
const register = () => userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));

async function typePriceAbove(cents: string) {
  const field = await screen.findByRole("textbox", { name: FIELD });
  await userEvent.clear(field);
  await userEvent.type(field, cents);
}

async function openForm(quantity: string, membership?: ReturnType<typeof restrictedTo>) {
  const result = renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}`, membership });
  await waitFor(() => expect(quantityBox()).toHaveFocus());
  await userEvent.type(quantityBox(), quantity);
  await answerNote();
  return result;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function openFreeForm() {
  renderPage(<PurchaseFormPage />);
  await choose("Produtor", "João da Silva");
  await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
  await userEvent.type(quantityBox(), "400");
  await userEvent.click(screen.getByRole("radio", { name: "Por um contrato" }));
  await choose("Contrato", "Contrato de compra 015");
}

async function question(message: string): Promise<string> {
  const text = await screen.findByText(message, { selector: "[role=alertdialog] *" });
  return plain(within(text.closest<HTMLElement>("[role=alertdialog]")!).getByText(/^Ficam /));
}

const confirm = () => userEvent.click(screen.getByRole("button", { name: "Lançar assim mesmo" }));

describe("Registrar compra: the sacks above a fixed-price contract", () => {
  beforeEach(() => resetNavigation());

  it("asks their price, filled in with the contract's, only when the purchase passes what is left", async () => {
    setup();
    await openForm("300");
    expect(plain(await screen.findByText(/^Preço do contrato: /))).toBe("Preço do contrato: R$ 110,00 / sc.");
    expect(priceAbove()).not.toBeInTheDocument();

    await userEvent.clear(quantityBox());
    await userEvent.type(quantityBox(), "400");
    expect(plain(await screen.findByText(/^Esta compra passa/))).toBe(
      "Esta compra passa do que falta no contrato: 300,00 sc.",
    );
    expect(priceAbove()).toHaveValue("110,00");
    expect(priceAbove()).toHaveAccessibleDescription(expect.stringMatching(/São 100,00\ssc\./));
    expect(summary()).toContain("R$ 110,00 / sc(preço do contrato)ValorR$ 44.000,00");

    await typePriceAbove("12000");
    expect(summary()).toContain(
      "300,00 sc a R$ 110,00 (preço do contrato)100,00 sc a R$ 120,00 (acima do contrato)ValorR$ 45.000,00",
    );
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("says both parts and the total before saving, and sends the grams the person saw", async () => {
    const { bodies } = setup({ refusals: [over] });
    await openForm("400");
    await typePriceAbove("12000");
    await register();

    expect(await question(ABOVE)).toBe(`Ficam ${TWO_PARTS}: total R$ 45.000,00.`);
    expect(screen.getByRole("alertdialog", { name: QUESTION })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    expect(bodies).toHaveLength(1);
    expect(bodies[0]).toMatchObject({
      contract: { contract_id: CONTRACT_ID },
      quantity: sacks(400),
      price_per_sack: 12_000,
      over_contract_quantity: sacks(100),
    });
    expect(bodies[0]).not.toHaveProperty("confirm_over_contract");

    await confirm();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(bodies).toHaveLength(2);
    expect(bodies[1]).toEqual({ ...bodies[0], confirm_over_contract: true });
  });

  it("asks with one part and sends no other price when the contract's is kept", async () => {
    const { bodies } = setup({ refusals: [over] });
    await openForm("400");
    await waitFor(() => expect(priceAbove()).toHaveValue("110,00"));
    await register();
    expect(await question(ABOVE)).toBe("Ficam 400,00 sc a R$ 110,00 (preço do contrato): total R$ 44.000,00.");
    await confirm();
    await waitFor(() => expect(bodies).toHaveLength(2));
    for (const body of bodies) {
      expect(body).not.toHaveProperty("price_per_sack");
      expect(body).not.toHaveProperty("over_contract_quantity");
    }
  });

  it("shows the new figures and asks again when another purchase entered meanwhile", async () => {
    const { bodies } = setup({ refusals: [over, { ...changed, contracts: [leaving(0)] }] });
    await openForm("400");
    await typePriceAbove("12000");
    await register();
    await question(ABOVE);
    await confirm();

    expect(await question(CHANGED)).toBe(ALL_ABOVE);
    expect(router.push).not.toHaveBeenCalled();
    await confirm();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(bodies).toHaveLength(3);
    expect(bodies[2]).toEqual({ ...bodies[1], over_contract_quantity: sacks(400) });
  });

  it("saves nothing when the person gives up, and leaves the new figures on the screen", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const { bodies } = setup({ refusals: [over, { ...changed, contracts: [leaving(0)] }] });
    await openForm("400");
    await typePriceAbove("12000");
    await register();
    await question(ABOVE);
    await confirm();
    await question(CHANGED);
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith(CHANGED));
    await waitFor(() =>
      expect(priceAbove()).toHaveAccessibleDescription(expect.stringMatching(/São 400,00\ssc\./)),
    );
    expect(priceAbove()).toHaveValue("120,00");
    expect(summary()).toContain("400,00 sc a R$ 120,00 (acima do contrato)ValorR$ 48.000,00");
    expect(bodies).toHaveLength(2);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows only the message when the contract can't be read again", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const { bodies } = setup({ refusals: [over, { ...changed, contracts: [] }] });
    await openForm("400");
    await typePriceAbove("12000");
    await register();
    await question(ABOVE);
    await confirm();
    await waitFor(() => expect(error).toHaveBeenCalledWith(CHANGED));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toHaveLength(2);
  });

  it("shows the field with the message, without asking, when the purchase still fitted on the screen", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const { bodies } = setup({ contracts: [leaving(400)], refusals: [{ ...over, contracts: [leaving(300)] }, over] });
    await openForm("400");
    await screen.findByText(/^Preço do contrato: /);
    await register();

    await waitFor(() => expect(priceAbove()).toHaveFocus());
    expect(priceAbove()).toHaveValue("110,00");
    expect(error).toHaveBeenCalledWith(ABOVE);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toHaveLength(1);

    await typePriceAbove("12000");
    await register();
    expect(await question(ABOVE)).toBe(`Ficam ${TWO_PARTS}: total R$ 45.000,00.`);
    await confirm();
    await waitFor(() => expect(bodies).toHaveLength(3));
    expect(bodies[2]).toMatchObject({
      price_per_sack: 12_000,
      over_contract_quantity: sacks(100),
      confirm_over_contract: true,
    });
  });

  it("doesn't ask with parcelas that no longer add up to the new total, and says so in them", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const { bodies } = setup({ refusals: [over, { ...changed, contracts: [leaving(0)] }] });
    await openForm("400");
    await typePriceAbove("12000");
    await userEvent.click(screen.getByRole("radio", { name: "Parcelar" }));
    const amount = await screen.findByRole("textbox", { name: "Valor da parcela 1" });
    await waitFor(() => expect(amount).toHaveValue("45.000,00"));
    await userEvent.clear(amount);
    await userEvent.type(amount, "4500000");
    await register();
    await question(ABOVE);
    await confirm();

    expect(await screen.findByText(/^A soma das parcelas deve ser igual a R\$\s48\.000,00\.$/)).toBeInTheDocument();
    expect(error).toHaveBeenCalledWith(CHANGED);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toHaveLength(2);
  });

  it("asks with the message alone when the contract was never read", async () => {
    const other = leaving(50, { id: OTHER_CONTRACT, number: "016" });
    const { bodies } = setup({ contracts: [leaving(300), other], refusals: [over] });
    server.use(
      http.get("/contracts/{id}", ({ response }) =>
        response.untyped(Response.json(errorBody("internal", "Erro interno."), { status: 500 })),
      ),
    );
    await openFreeForm();
    await answerNote();
    await register();

    const message = await screen.findByText(ABOVE, { selector: "[role=alertdialog] *" });
    expect(message.closest("[role=alertdialog]")).not.toHaveTextContent("Ficam");
    await confirm();
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toEqual({ ...bodies[0], confirm_over_contract: true });
  });

  it("sends the same purchase after a lost answer, even with the contract already counting it", async () => {
    const world = setup({ refusals: [over, { ...lost, contracts: [leaving(0)] }] });
    const { queryClient } = await openForm("400");
    await typePriceAbove("12000");
    await register();
    await question(ABOVE);
    await confirm();
    expect(await screen.findByText(/^Não recebemos a resposta do servidor/)).toBeInTheDocument();
    await waitFor(() =>
      expect(queryClient.getQueryData<Contract>(contractKeys.detail(CONTRACT_ID))?.delivered).toBe(sacks(1_000)),
    );
    expect(priceAbove()).toHaveAccessibleDescription(expect.stringMatching(/São 100,00\ssc\./));
    expect(summary()).toContain("ValorR$ 45.000,00");

    await register();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(world.bodies).toHaveLength(3);
    expect(world.bodies[2]).toEqual(world.bodies[1]);
    expect(world.keys[2]).toBe(world.keys[1]);
  });

  it("takes the other price away when nothing passes the contract any more", async () => {
    const { bodies } = setup({ refusals: [{ ...onlyAbove, contracts: [leaving(500)] }] });
    await openForm("400");
    await typePriceAbove("12000");
    await register();
    expect(await screen.findByText(ONLY_ABOVE)).toBeInTheDocument();
    await waitFor(() => expect(priceAbove()).not.toBeInTheDocument());
    await register();
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).not.toHaveProperty("price_per_sack");
    expect(bodies[1]).not.toHaveProperty("over_contract_quantity");
  });

  it("asks the negative balance and the contract once each", async () => {
    const { bodies } = setup({ refusals: [negative, over] });
    await openForm("400");
    await typePriceAbove("12000");
    await register();
    await userEvent.click(await screen.findByRole("button", { name: "Lançar assim" }));
    await question(ABOVE);
    await confirm();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/comercial/compras/${PURCHASE_ID}`));
    expect(bodies).toHaveLength(3);
    expect(bodies[2]).toEqual({ ...bodies[0], confirm_negative_balance: true, confirm_over_contract: true });
  });

  it("asks for the price when it is erased", async () => {
    const { bodies } = setup();
    await openForm("400");
    await userEvent.clear(await screen.findByRole("textbox", { name: FIELD }));
    await register();
    expect(await screen.findByText("Informe o preço por saca.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);
  });

  it("starts from the other contract's price when another one is chosen", async () => {
    const other = leaving(50, { id: OTHER_CONTRACT, number: "016", price_per_sack: 10_000 });
    setup({ contracts: [leaving(300), other] });
    await openFreeForm();
    await typePriceAbove("12000");
    await choose("Contrato", "Contrato de compra 016");
    await waitFor(() => expect(priceAbove()).toHaveValue("100,00"));
    expect(priceAbove()).toHaveAccessibleDescription(expect.stringMatching(/São 350,00\ssc\./));
  });

  it.each([
    ["a fixar", leaving(300, { pricing: "to_be_fixed", price_per_sack: null, premium: 100 })],
    ["by value", aContractByValue({ partner_name: "João da Silva" })],
  ])("keeps one price for a contract %s", async (_kind, contract) => {
    setup({ contracts: [contract] });
    await openForm("900");
    expect(await screen.findByRole("textbox", { name: "Preço por saca" })).toBeInTheDocument();
    expect(priceAbove()).not.toBeInTheDocument();
  });

  it("lets who has no Negociar preço type it while that permission is not enforced", async () => {
    setup();
    await openForm(
      "400",
      restrictedTo("purchase:create", "partner:read", "product:read", "harvest:read", "board_price:read", "contract:read"),
    );
    await typePriceAbove("12000");
    expect(priceAbove()).toHaveValue("120,00");
  });
});

describe("Definir preço: the sacks above a fixed-price contract", () => {
  const pending = aPurchase({
    status: "pending",
    contract_id: null,
    contract_kind: null,
    contract_partner_name: null,
    contract_pricing: null,
    contract_price_per_sack: null,
    contract_quantity: null,
    quantity: sacks(400),
    value: null,
    items: [],
  });

  async function openDialog() {
    renderPage(<PurchasePriceDialog open onOpenChange={() => undefined} purchase={pending} />);
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Por um contrato" }));
    await typePriceAbove("12000");
    return dialog;
  }

  const submit = (dialog: HTMLElement) =>
    userEvent.click(within(dialog).getByRole("button", { name: "Definir preço" }));

  it("shows the field with the message, without asking, when the purchase still fitted on the screen", async () => {
    const error = vi.spyOn(notify, "error").mockImplementation(() => 1);
    const { bodies } = setup({ contracts: [leaving(400)], refusals: [{ ...over, contracts: [leaving(300)] }] });
    renderPage(<PurchasePriceDialog open onOpenChange={() => undefined} purchase={pending} />);
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Por um contrato" }));
    await within(dialog).findByText(/^Preço do contrato: /);
    await submit(dialog);

    await waitFor(() => expect(priceAbove()).toHaveFocus());
    expect(error).toHaveBeenCalledWith(ABOVE);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(bodies).toHaveLength(1);
  });

  it("shows both parts, asks with the total, and asks again with the new figures", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const { bodies } = setup({ refusals: [over, { ...changed, contracts: [leaving(0)] }] });
    const dialog = await openDialog();
    expect(plain(within(dialog).getByText(/^Preço: 300.*45\.000,00$/))).toBe(
      `Preço: ${TWO_PARTS} · Valor: R$ 45.000,00`,
    );
    await submit(dialog);
    expect(await question(ABOVE)).toBe(`Ficam ${TWO_PARTS}: total R$ 45.000,00.`);
    await confirm();
    expect(await question(CHANGED)).toBe(ALL_ABOVE);
    await confirm();
    await waitFor(() => expect(success).toHaveBeenCalledWith("Preço definido."));
    const first = {
      contract: { contract_id: CONTRACT_ID },
      price_per_sack: 12_000,
      over_contract_quantity: sacks(100),
    };
    expect(bodies).toEqual([
      first,
      { ...first, confirm_over_contract: true },
      { ...first, confirm_over_contract: true, over_contract_quantity: sacks(400) },
    ]);
  });

  it("takes the other price away when nothing passes the contract any more", async () => {
    const { bodies } = setup({ refusals: [{ ...onlyAbove, contracts: [leaving(500)] }] });
    const dialog = await openDialog();
    await submit(dialog);
    expect(await within(dialog).findByText(ONLY_ABOVE)).toBeInTheDocument();
    await waitFor(() => expect(priceAbove()).not.toBeInTheDocument());
    await submit(dialog);
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toEqual({ contract: { contract_id: CONTRACT_ID } });
  });
});
