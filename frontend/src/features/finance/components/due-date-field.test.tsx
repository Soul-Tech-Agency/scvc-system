import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { financeSettingsKeys } from "../api/keys";
import type { RegisterPurchaseBody, UpdatePurchaseBody } from "../api/purchases";
import type { UpdateSaleBody } from "../api/sales";
import {
  BOARD_PRICE_ID,
  BUYER_ID,
  CONTRACT_ID,
  HARVEST_ID,
  PRODUCER_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
  aPurchase,
  aSale,
  aSaleAllocation,
  aTicketToSplit,
  sacks,
} from "../test/factories";
import {
  answerNote,
  farmCompany,
  renderPage,
  serveBoardPrices,
  serveContract,
  serveContracts,
  serveDefaultDue,
  serveHarvests,
  servePartners,
  serveProducts,
} from "../test/helpers";
import { PurchaseFormPage } from "./purchase-form";
import { PurchasePriceDialog } from "./purchase-price-dialog";
import { SalePriceDialog } from "./sale-price-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const NOW = Date.parse("2026-03-10T15:30:20.000-03:00");
const PAST = "Essa data já passou: a conta nasce vencida. Confira.";
const UNREAD = "Não foi possível ver o prazo padrão. Sem uma data aqui, o vencimento é calculado ao salvar.";
const MEMBER = ["purchase:create", "partner:read", "product:read", "harvest:read", "board_price:read", "stock_balance:read"] as const;
const CHANGE = "Mudar o prazo padrão (abre em outra aba)";
const DUE: Record<string, string> = { "2026-03-10": "2026-03-17", "2026-03-06": "2026-03-13" };

type Answer = "saved" | "lost" | { code: string; message: string; field: string };

const fiveDays = () => serveDefaultDue((on) => ({ purchase: { business_days: 5, due_on: DUE[on] ?? on } }));

const failingDue = () =>
  server.use(http.get("/finance/default-due", ({ response }) => response.untyped(new HttpResponse(null, { status: 500 }))));

function setup(answers: Answer[] = [], contracts = [] as ReturnType<typeof aContract>[]) {
  const bodies: RegisterPurchaseBody[] = [];
  servePartners([aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] })]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveBoardPrices(() => [aBoardPrice({ effective_at: "2026-03-05T11:00:00Z", price_per_sack: 12_000 })]);
  serveContracts(() => contracts);
  serveContract((id) => contracts.find((contract) => contract.id === id) ?? null);
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      bodies.push(await request.json());
      const answer = answers.shift() ?? "saved";
      if (answer === "lost") return response.untyped(HttpResponse.error());
      if (answer === "saved") {
        return response(201).json({ negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
      }
      return response(422).json(errorBody(answer.code, answer.message, answer.field));
    }),
  );
  return bodies;
}

const dueBox = () => screen.getByRole("textbox", { name: "Vencimento" });
const submit = () => userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function retype(box: HTMLElement, text: string) {
  await userEvent.clear(box);
  await userEvent.type(box, text);
}

async function boughtOn(date: string) {
  await retype(screen.getByRole("textbox", { name: "Data da compra" }), date);
  await retype(screen.getByRole("textbox", { name: "Hora da compra" }), "11:00");
}

async function fill() {
  await choose("Produtor", "João da Silva");
  if (!screen.getByRole("combobox", { name: "Produto" }).textContent?.includes("Soja")) await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
  await retype(screen.getByRole("textbox", { name: "Quantidade" }), "200");
  await screen.findByText(/^Lousa usada: R\$/);
  await answerNote();
}

beforeEach(() => {
  resetNavigation();
  vi.useFakeTimers({ toFake: ["Date"], now: NOW });
});
afterEach(() => vi.useRealTimers());

describe("the due date of a purchase", () => {
  it("starts with the company's term, says where it comes from, and sends the date shown", async () => {
    const bodies = setup();
    const asked = fiveDays();
    renderPage(<PurchaseFormPage />);
    await fill();
    await waitFor(() => expect(dueBox()).toHaveValue("17/03/2026"));
    expect(dueBox()).toHaveAccessibleDescription(
      "A conta a pagar vence em 17/03/2026: 5 dias úteis depois da compra, o prazo padrão da companhia.",
    );
    const link = screen.getByRole("link", { name: CHANGE });
    expect(link).toHaveAttribute("href", "/financeiro/configuracoes#prazos");
    expect(link).toHaveAttribute("target", "_blank");
    expect(asked.queries.map((query) => query.get("on"))).toEqual(["2026-03-10"]);
    const summary = screen.getByRole("heading", { name: "Resumo" }).closest("section");
    expect(summary).toHaveTextContent("Vencimento17/03/2026");

    await submit();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies[0]).toMatchObject({ purchased_on: "2026-03-10", due_on: "2026-03-17" });
  });

  it("reads the default of the new day, keeps a typed date, and goes back to the default", async () => {
    const bodies = setup();
    fiveDays();
    renderPage(<PurchaseFormPage />);
    await fill();
    await boughtOn("06/03/2026");
    await waitFor(() => expect(dueBox()).toHaveValue("13/03/2026"));

    await retype(dueBox(), "31/03/2026");
    expect(dueBox()).toHaveAccessibleDescription("A conta a pagar vence em 31/03/2026. O padrão seria 13/03/2026.");
    await boughtOn("10/03/2026");
    await waitFor(() =>
      expect(dueBox()).toHaveAccessibleDescription("A conta a pagar vence em 31/03/2026. O padrão seria 17/03/2026."),
    );
    expect(dueBox()).toHaveValue("31/03/2026");

    await userEvent.click(screen.getByRole("radio", { name: "Parcelar" }));
    await userEvent.click(screen.getByRole("radio", { name: "Uma conta, no vencimento" }));
    expect(dueBox()).toHaveValue("31/03/2026");
    await userEvent.click(screen.getByRole("button", { name: "Usar o padrão" }));
    expect(dueBox()).toHaveValue("17/03/2026");
    await waitFor(() => expect(dueBox()).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Usar o padrão" })).not.toBeInTheDocument();
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.due_on).toBe("2026-03-17");
  });

  it("sends the purchase's own day when the person pays in cash", async () => {
    const bodies = setup();
    fiveDays();
    renderPage(<PurchaseFormPage />);
    await fill();
    await retype(dueBox(), "10/03/2026");
    expect(dueBox()).toHaveAccessibleDescription("A conta a pagar vence em 10/03/2026. O padrão seria 17/03/2026.");
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.due_on).toBe("2026-03-10");
  });

  it("refuses a date before the purchase, an invalid one and an empty one", async () => {
    const bodies = setup();
    fiveDays();
    renderPage(<PurchaseFormPage />);
    await fill();
    await retype(dueBox(), "09/03/2026");
    await submit();
    const before = "O vencimento não pode ser antes da data da compra.";
    expect(await screen.findByText(before)).toBeInTheDocument();
    await waitFor(() => expect(dueBox()).toHaveFocus());
    await retype(dueBox(), "31/02/2026");
    expect(await screen.findByText("Data inválida. Use dd/mm/aaaa.")).toBeInTheDocument();
    await userEvent.clear(dueBox());
    expect(await screen.findByText("Informe uma data.")).toBeInTheDocument();
    expect(bodies).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Usar o padrão" }));
    expect(screen.queryByText("Informe uma data.")).not.toBeInTheDocument();
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.due_on).toBe("2026-03-17");
  });

  it("checks the typed date again when the day of the purchase changes", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await retype(dueBox(), "09/03/2026");
    await submit();
    expect(await screen.findByText("O vencimento não pode ser antes da data da compra.")).toBeInTheDocument();
    await boughtOn("06/03/2026");
    await waitFor(() =>
      expect(screen.queryByText("O vencimento não pode ser antes da data da compra.")).not.toBeInTheDocument(),
    );
  });

  it("warns about a day that has passed and still saves", async () => {
    const bodies = setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await boughtOn("06/03/2026");
    await waitFor(() => expect(dueBox()).toHaveValue("06/03/2026"));
    expect(dueBox()).toHaveAccessibleDescription(`A conta a pagar vence em 06/03/2026. ${PAST}`);
    expect(screen.getByRole("link", { name: "Definir um prazo padrão (abre em outra aba)" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]?.due_on).toBe("2026-03-06");
  });

  it("saves without a date while the default is on its way", async () => {
    const bodies = setup();
    server.use(http.get("/finance/default-due", () => new Promise<never>(() => undefined)));
    renderPage(<PurchaseFormPage />);
    await fill();
    expect(dueBox()).toHaveValue("");
    expect(dueBox()).toBeEnabled();
    expect(dueBox()).toHaveAccessibleDescription("Calculando o vencimento…");
    await submit();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(bodies[0]).not.toHaveProperty("due_on");
  });

  it("says when the default can't be read, sends nothing, and reads it again when asked", async () => {
    const bodies = setup([{ code: "invalid", message: "Confira o peso.", field: "quantity" }]);
    failingDue();
    renderPage(<PurchaseFormPage />);
    await fill();
    await waitFor(() => expect(dueBox()).toHaveAccessibleDescription(UNREAD));
    expect(dueBox()).toHaveValue("");
    await submit();
    expect(await screen.findByText("Confira o peso.")).toBeInTheDocument();
    expect(bodies[0]).not.toHaveProperty("due_on");

    fiveDays();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    await waitFor(() => expect(dueBox()).toHaveValue("17/03/2026"));
    expect(dueBox()).toHaveFocus();
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]?.due_on).toBe("2026-03-17");
  });

  it("asks for no date with parcelas, a contract or no price, and starts the first parcela on the default", async () => {
    const bodies = setup([], [aContract({ partner_name: "João da Silva", pricing: "fixed", price_per_sack: 6_000 })]);
    fiveDays();
    renderPage(<PurchaseFormPage />);
    await fill();
    await retype(dueBox(), "31/03/2026");
    await userEvent.click(screen.getByRole("radio", { name: "Definir depois" }));
    expect(screen.queryByRole("textbox", { name: "Vencimento" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Por um contrato" }));
    expect(await screen.findByText(/^Preço do contrato/)).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Vencimento" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("radio", { name: "Pela lousa do dia" }));
    await userEvent.click(screen.getByRole("radio", { name: "Parcelar" }));
    expect(screen.queryByRole("textbox", { name: "Vencimento" })).not.toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Vencimento da parcela 1" })).toHaveValue("17/03/2026"));
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ installments: [{ due_on: "2026-03-17", amount: 2_400_000 }] });
    expect(bodies[0]).not.toHaveProperty("due_on");
  });

  it("sends nothing about the date with a contract, even after one was typed", async () => {
    const bodies = setup([], [aContract({ partner_name: "João da Silva", pricing: "fixed", price_per_sack: 6_000 })]);
    fiveDays();
    renderPage(<PurchaseFormPage />);
    await fill();
    await retype(dueBox(), "31/03/2026");
    await userEvent.click(screen.getByRole("radio", { name: "Por um contrato" }));
    expect(await screen.findByText(/^Preço do contrato/)).toBeInTheDocument();
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ contract: { contract_id: CONTRACT_ID } });
    expect(bodies[0]).not.toHaveProperty("due_on");
  });

  it("sends the same date again after a lost answer, whatever the default became", async () => {
    const bodies = setup(["lost"]);
    let days = 5;
    serveDefaultDue(() => ({ purchase: { business_days: days, due_on: days === 5 ? "2026-03-17" : "2026-03-24" } }));
    const { queryClient } = renderPage(<PurchaseFormPage />);
    await fill();
    await waitFor(() => expect(dueBox()).toHaveValue("17/03/2026"));
    await submit();
    expect(await screen.findByText(/^Não recebemos a resposta do servidor/)).toBeInTheDocument();
    days = 10;
    await act(() => queryClient.invalidateQueries({ queryKey: financeSettingsKeys.defaultDue() }));
    await waitFor(() =>
      expect(dueBox()).toHaveAccessibleDescription("A conta a pagar vence em 17/03/2026. O padrão seria 24/03/2026."),
    );
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[0]?.due_on).toBe("2026-03-17");
    expect(bodies[1]).toEqual(bodies[0]);
  });

  it("adds no date to a purchase whose first try went without one", async () => {
    const bodies = setup(["lost"]);
    failingDue();
    const { queryClient } = renderPage(<PurchaseFormPage />);
    await fill();
    await waitFor(() => expect(dueBox()).toHaveAccessibleDescription(UNREAD));
    await submit();
    expect(await screen.findByText(/^Não recebemos a resposta do servidor/)).toBeInTheDocument();
    fiveDays();
    await act(() => queryClient.invalidateQueries({ queryKey: financeSettingsKeys.defaultDue() }));
    await waitFor(() => expect(dueBox()).toHaveValue("17/03/2026"));
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toEqual(bodies[0]);
    expect(bodies[1]).not.toHaveProperty("due_on");
  });

  it("starts the next purchase on the default again", async () => {
    setup();
    fiveDays();
    renderPage(<PurchaseFormPage />);
    await fill();
    await retype(dueBox(), "31/03/2026");
    const [another] = screen.getAllByRole("button", { name: "Registrar e adicionar outra" });
    await userEvent.click(another!);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Quantidade" })).toHaveValue(""));
    expect(dueBox()).toHaveValue("17/03/2026");
  });

  it("puts the server's refusal of the date under it", async () => {
    const message = "O vencimento só pode ser escolhido junto com o preço de uma compra sem contrato.";
    setup([{ code: "invalid", message, field: "due_on" }]);
    fiveDays();
    renderPage(<PurchaseFormPage />);
    await fill();
    await waitFor(() => expect(dueBox()).toHaveValue("17/03/2026"));
    await submit();
    await waitFor(() => expect(dueBox()).toHaveAccessibleDescription(expect.stringContaining(message)));
    await waitFor(() => expect(dueBox()).toHaveFocus());
  });

  it("offers the settings only to an owner", async () => {
    setup();
    fiveDays();
    renderPage(<PurchaseFormPage />, { membership: restrictedTo(...MEMBER) });
    await fill();
    await waitFor(() => expect(dueBox()).toHaveValue("17/03/2026"));
    expect(screen.queryByRole("link", { name: CHANGE })).not.toBeInTheDocument();
  });

  it("shows the lousa's price again when the way to price changes after the field came back filled", async () => {
    const toFix = aContract({ partner_name: "João da Silva", pricing: "to_be_fixed", price_per_sack: null, premium: 0 });
    const bodies = setup([], [toFix]);
    serveHarvests([aHarvest({ id: HARVEST_ID }), aHarvest({ id: "01960000-0000-7000-8000-0000000000f9", name: "Soja 2024/25" })]);
    renderPage(<PurchaseFormPage />);
    await fill();
    await userEvent.click(screen.getByRole("radio", { name: "Por um contrato" }));
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Contrato" })).toHaveTextContent(/Contrato de compra/));
    const price = () => screen.getByRole("textbox", { name: "Preço por saca" });
    await waitFor(() => expect(price()).toHaveValue("120,00"));
    await retype(price(), "12100");
    await choose("Safra", "Soja 2024/25");
    await choose("Safra", "Soja 2025/26");
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Contrato" })).toHaveTextContent(/Contrato de compra/));
    await waitFor(() => expect(price()).toHaveValue("121,00"));
    await userEvent.click(screen.getByRole("radio", { name: "Pela lousa do dia" }));
    expect(price()).toHaveValue("120,00");
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).not.toHaveProperty("price_per_sack");
  });
});

describe("the due date of a price given later", () => {
  const purchase = aPurchase({
    status: "pending",
    contract_id: null,
    contract_kind: null,
    contract_partner_name: null,
    contract_pricing: null,
    contract_price_per_sack: null,
    contract_quantity: null,
    contract_payment_modality: null,
    purchased_on: "2026-03-02",
    value: null,
    items: [
      { quantity: sacks(200), price_per_sack: null, value: null, board_price: null, board_price_effective_at: null, board_price_id: null },
    ],
  });
  const sale = aSale({
    status: "pending",
    buyer_id: BUYER_ID,
    buyer_name: "Empresa B",
    contract_id: null,
    contract_number: null,
    price_per_sack: null,
    sold_on: "2026-03-02",
  });

  function serveSavedPurchase() {
    const bodies: UpdatePurchaseBody[] = [];
    serveBoardPrices(() => [aBoardPrice({ effective_at: "2026-03-01T11:00:00Z", price_per_sack: 12_000 })]);
    server.use(
      http.patch("/purchases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aPurchase({ ...purchase, status: "priced" }) });
      }),
    );
    return bodies;
  }

  function serveSavedSale() {
    const bodies: UpdateSaleBody[] = [];
    servePartners([aPartner({ id: BUYER_ID, name: "Empresa B" })]);
    server.use(
      http.patch("/sales/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aSale({ ...sale, status: "priced" }) });
      }),
    );
    return bodies;
  }

  const terms = () =>
    serveDefaultDue((on) => ({
      sale: { business_days: 1, due_on: on === "2026-03-10" ? "2026-03-11" : "2026-03-03" },
      purchase: { business_days: 5, due_on: on === "2026-03-10" ? "2026-03-17" : "2026-03-09" },
    }));

  it("counts a purchase from today and sends the date shown", async () => {
    const bodies = serveSavedPurchase();
    const asked = terms();
    const onOpenChange = vi.fn();
    renderPage(<PurchasePriceDialog open onOpenChange={onOpenChange} purchase={purchase} />);
    await screen.findByText(/^Lousa usada: R\$/);
    await waitFor(() => expect(dueBox()).toHaveValue("17/03/2026"));
    expect(dueBox()).toHaveAccessibleDescription(
      "A conta a pagar vence em 17/03/2026: 5 dias úteis depois de hoje, o prazo padrão da companhia.",
    );
    expect(asked.queries.map((query) => query.get("on"))).toEqual(["2026-03-10"]);
    expect(screen.getByText("Para dividir a conta a pagar em parcelas, edite a conta depois.")).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Definir preço" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ spot_price: { board_price_id: BOARD_PRICE_ID, premium: 0 }, due_on: "2026-03-17" }]);
  });

  it("refuses a date before the purchase in the dialog too", async () => {
    const bodies = serveSavedPurchase();
    terms();
    renderPage(<PurchasePriceDialog open onOpenChange={vi.fn()} purchase={purchase} />);
    await screen.findByText(/^Lousa usada: R\$/);
    await retype(dueBox(), "01/03/2026");
    await userEvent.click(screen.getByRole("button", { name: "Definir preço" }));
    expect(await screen.findByText("O vencimento não pode ser antes da data da compra.")).toBeInTheDocument();
    expect(bodies).toEqual([]);
  });

  it("keeps the day of the sale when the person types it, and warns that it has passed", async () => {
    const bodies = serveSavedSale();
    terms();
    const onOpenChange = vi.fn();
    renderPage(<SalePriceDialog open onOpenChange={onOpenChange} sale={sale} />);
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(dueBox()).toHaveValue("11/03/2026"));
    expect(dueBox()).toHaveAccessibleDescription(
      "A conta a receber vence em 11/03/2026: 1 dia útil depois de hoje, o prazo padrão da companhia.",
    );
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "5800");
    await retype(dueBox(), "02/03/2026");
    expect(dueBox()).toHaveAccessibleDescription(`A conta a receber vence em 02/03/2026. O padrão seria 11/03/2026. ${PAST}`);
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(onOpenChange).toHaveBeenCalledWith(false));
    expect(bodies).toEqual([{ price_per_sack: 5_800, due_on: "2026-03-02" }]);
  });

  it("starts on the date of the conta that a price for the whole sale replaces", async () => {
    const bodies = serveSavedSale();
    const asked = terms();
    const split = aTicketToSplit({
      sold_on: "2026-03-02",
      allocations: [aSaleAllocation({ contract_pricing: "to_be_fixed", contract_price_per_sack: null, value: null })],
      unallocated_quantity: 57_280_200,
      price_per_sack: 12_000,
      title_id: "remainder-title",
      title_amount: 11_456_040,
      title_next_due_on: "2026-03-31",
    });
    renderPage(<SalePriceDialog open onOpenChange={vi.fn()} sale={split} />);
    const dialog = await screen.findByRole("dialog");
    await userEvent.click(within(dialog).getByRole("radio", { name: "Preço digitado" }));
    expect(dueBox()).toHaveValue("31/03/2026");
    expect(dueBox()).toHaveAccessibleDescription("A conta a receber vence em 31/03/2026, como já estava.");
    expect(screen.queryByRole("link", { name: CHANGE })).not.toBeInTheDocument();
    await retype(dueBox(), "15/04/2026");
    expect(dueBox()).toHaveAccessibleDescription("A conta a receber vence em 15/04/2026. Antes, vencia em 31/03/2026.");
    await userEvent.click(screen.getByRole("button", { name: "Voltar para 31/03/2026" }));
    await waitFor(() => expect(dueBox()).toHaveValue("31/03/2026"));
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Preço por saca" }), "12100");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir comprador e preço" }));
    const question = await screen.findByRole("alertdialog", { name: "Desfazer a divisão desta venda?" });
    expect(question).toHaveTextContent("vencendo em 31/03/2026.");
    await userEvent.click(within(question).getByRole("button", { name: "Desfazer a divisão" }));
    await waitFor(() =>
      expect(bodies).toEqual([
        { price_per_sack: 12_100, due_on: "2026-03-31", version: 3, confirm_end_allocations: true },
      ]),
    );
    expect(asked.queries).toEqual([]);
  });

  it("goes back to the default after the way to charge changed twice", async () => {
    serveSavedSale();
    serveContracts(() => []);
    terms();
    renderPage(<SalePriceDialog open onOpenChange={vi.fn()} sale={sale} />);
    await screen.findByRole("dialog");
    await waitFor(() => expect(dueBox()).toHaveValue("11/03/2026"));
    await retype(dueBox(), "31/03/2026");
    await userEvent.click(screen.getByRole("radio", { name: "Contrato de venda" }));
    await userEvent.click(screen.getByRole("radio", { name: "Preço digitado" }));
    expect(dueBox()).toHaveValue("31/03/2026");
    await userEvent.click(screen.getByRole("button", { name: "Usar o padrão" }));
    await waitFor(() => expect(dueBox()).toHaveValue("11/03/2026"));
  });

  it("only shows the date when a sale that already had its price gets a buyer", async () => {
    const bodies = serveSavedSale();
    terms();
    const success = vi.spyOn(notify, "success");
    renderPage(
      <SalePriceDialog open onOpenChange={vi.fn()} sale={aSale({ ...sale, buyer_id: null, buyer_name: null, price_per_sack: 5_800 })} />,
    );
    await screen.findByRole("dialog");
    await waitFor(() => expect(dueBox()).toHaveValue("11/03/2026"));
    await choose("Comprador", "Empresa B");
    await userEvent.click(screen.getByRole("button", { name: "Definir comprador e preço" }));
    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(bodies).toEqual([{ buyer_id: BUYER_ID }]);
  });

  it("never sends a farm to settings it doesn't have", async () => {
    serveSavedSale();
    renderPage(<SalePriceDialog open onOpenChange={vi.fn()} sale={sale} />, { company: farmCompany });
    await screen.findByRole("dialog");
    await waitFor(() => expect(dueBox()).toHaveValue("02/03/2026"));
    expect(screen.queryByRole("link", { name: /prazo padrão/ })).not.toBeInTheDocument();
  });
});
