import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { aHarvest, aPartner, aProduct, aStockBalance, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";

import type { BoardPrice } from "../api/board-prices";
import { boardPriceKeys } from "../api/keys";
import type { RegisterPurchaseBody } from "../api/purchases";
import { SERVER_CLOCK_PATH } from "../api/server-clock";
import {
  CONTRACT_ID,
  HARVEST_ID,
  PRODUCER_ID,
  SOY_ID,
  aBoardPrice,
  aContract,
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
  serveServerClock,
} from "../test/helpers";
import { PurchaseFormPage } from "./purchase-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const NOW = Date.parse("2026-03-10T15:30:20.000-03:00");
const morning = aBoardPrice({ id: "bp-morning", effective_at: "2026-03-10T11:00:00Z", price_per_sack: 12_000 });
const afternoon = aBoardPrice({ id: "bp-afternoon", effective_at: "2026-03-10T17:00:00Z", price_per_sack: 12_150 });
const newest = aBoardPrice({ id: "bp-newest", effective_at: "2026-03-10T18:31:50Z", price_per_sack: 12_300 });

type Answer = "saved" | "lost" | { code: string; message: string; field?: string };

function setup(answers: Answer[] = []) {
  const world = { prices: [afternoon, morning] as BoardPrice[], bodies: [] as RegisterPurchaseBody[] };
  servePartners([aPartner({ id: PRODUCER_ID, name: "João da Silva", types: ["producer"] })]);
  serveProducts([aProduct({ id: SOY_ID })]);
  serveHarvests([aHarvest({ id: HARVEST_ID })]);
  serveBoardPrices(() => world.prices);
  serveContracts(() => []);
  server.use(
    http.get("/stock-balances", ({ response }) =>
      response(200).json({
        data: [aStockBalance({ owner_id: PRODUCER_ID, harvest_id: HARVEST_ID, quantity: sacks(600) })],
        meta: { page: 1, per_page: 100, total: 1 },
      }),
    ),
    http.post("/purchases", async ({ request, response }) => {
      world.bodies.push(await request.json());
      const answer = answers.shift() ?? "saved";
      if (answer === "lost") return response.untyped(HttpResponse.error());
      if (answer === "saved") {
        return response(201).json({ negative_balances: [], data: aPurchase({ stock_movement_id: null }) });
      }
      const { error } = errorBody(answer.code, answer.message);
      return response(422).json({ error: { ...error, field: answer.field ?? null } });
    }),
  );
  return world;
}

const dateBox = () => screen.getByRole("textbox", { name: "Data da compra" });
const timeBox = () => screen.getByRole("textbox", { name: "Hora da compra" });
const boardPriceLine = async () => (await screen.findByText(/^Lousa usada: R\$/)).textContent?.replace(/\u00a0/g, " ");
const submit = () => userEvent.click(screen.getByRole("button", { name: "Registrar compra" }));

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function retype(box: HTMLElement, text: string) {
  await userEvent.clear(box);
  await userEvent.type(box, text);
}

async function fill() {
  await choose("Produtor", "João da Silva");
  if (!screen.getByRole("combobox", { name: "Produto" }).textContent?.includes("Soja")) await choose("Produto", "Soja");
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Safra" })).toHaveTextContent("Soja 2025/26"));
  await retype(screen.getByRole("textbox", { name: "Quantidade" }), "200");
  await answerNote();
}

describe("Registrar compra: the moment of the purchase", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"], now: NOW });
  });
  afterEach(() => vi.useRealTimers());

  it("starts with now and sends the exact instant of the click (AC-13, AC-14)", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    expect(dateBox()).toHaveValue("10/03/2026");
    expect(timeBox()).toHaveValue("15:30");
    expect(timeBox()).toBeRequired();
    expect(timeBox()).toHaveAccessibleDescription("Vale a lousa deste horário.");
    await fill();
    expect(await boardPriceLine()).toBe("Lousa usada: R$ 121,50 · em vigor às 15:30 de 10/03/2026");
    vi.setSystemTime(NOW + 17_250);
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      purchased_on: "2026-03-10",
      purchased_at: "2026-03-10T15:30:38.250-03:00",
      spot_price: { board_price_id: "bp-afternoon" },
    });
  });

  it("corrects a device clock behind the server, so a lousa posted seconds ago is used (AC-14)", async () => {
    const world = setup();
    world.prices = [newest, afternoon, morning];
    serveServerClock(120_000);
    renderPage(<PurchaseFormPage />);
    await waitFor(() => expect(timeBox()).toHaveValue("15:32"));
    await fill();
    expect(await boardPriceLine()).toBe("Lousa usada: R$ 123,00 · em vigor às 15:32 de 10/03/2026");
    await submit();
    await waitFor(() => expect(world.bodies).toHaveLength(1));
    expect(world.bodies[0]).toMatchObject({
      purchased_at: "2026-03-10T15:32:21.000-03:00",
      spot_price: { board_price_id: "bp-newest" },
    });
  });

  it("never sends a moment before the lousa shown when the server's clock can't be read (AC-14)", async () => {
    const world = setup();
    world.prices = [newest, afternoon, morning];
    server.use(http.untyped.head(`${window.location.origin}${SERVER_CLOCK_PATH}`, () => HttpResponse.error()));
    renderPage(<PurchaseFormPage />);
    await fill();
    expect(await boardPriceLine()).toContain("R$ 123,00");
    await submit();
    await waitFor(() => expect(world.bodies).toHaveLength(1));
    expect(world.bodies[0]?.purchased_at).toBe("2026-03-10T15:31:50.001-03:00");
  });

  it("turns to the new day at midnight, also with the time in focus (AC-14)", async () => {
    vi.setSystemTime(Date.parse("2026-03-10T23:59:50.000-03:00"));
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await boardPriceLine();
    await userEvent.click(timeBox());
    expect(dateBox()).toHaveValue("10/03/2026");
    expect(timeBox()).toHaveValue("23:59");
    vi.setSystemTime(Date.parse("2026-03-11T00:00:10.000-03:00"));
    await waitFor(() => expect(dateBox()).toHaveValue("11/03/2026"));
    expect(timeBox()).toHaveValue("00:00");
    expect(await boardPriceLine()).toBe("Lousa usada: R$ 121,50 · em vigor às 00:00 de 11/03/2026");
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({
      purchased_on: "2026-03-11",
      purchased_at: expect.stringMatching(/^2026-03-11T00:00:1\d\.\d{3}-03:00$/),
    });
  });

  it("says that the lousa was not loaded while its read fails, never that one must be posted (AC-15)", async () => {
    const world = setup();
    server.use(http.get("/board-prices", ({ response }) => response(403).json(errorBody("forbidden", "Sem acesso."))));
    renderPage(<PurchaseFormPage />);
    await fill();
    const retry = await screen.findByText("Não foi possível carregar. Tentar de novo.");
    await submit();
    expect(await screen.findByText("A lousa ainda não foi carregada.")).toBeInTheDocument();
    expect(screen.queryByText("Lance a lousa ou mude a data ou a hora.")).not.toBeInTheDocument();
    expect(world.bodies).toHaveLength(0);

    world.prices = [];
    serveBoardPrices(() => world.prices);
    await userEvent.click(retry);
    expect(await screen.findByText("Lance a lousa ou mude a data ou a hora.")).toBeInTheDocument();
    expect(screen.queryByText("A lousa ainda não foi carregada.")).not.toBeInTheDocument();
  });

  it("empties the time on a past date and asks only for it (AC-13)", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await boardPriceLine();
    await retype(dateBox(), "09/03/2026");
    expect(timeBox()).toHaveValue("");
    expect(await screen.findByText("Informe a data e a hora para ver a lousa.")).toBeInTheDocument();
    await submit();
    expect(await screen.findByText("Informe a hora da compra.")).toBeInTheDocument();
    await waitFor(() => expect(timeBox()).toHaveFocus());
    expect(screen.queryByText("Lance a lousa ou mude a data ou a hora.")).not.toBeInTheDocument();
    expect(bodies).toHaveLength(0);

    await retype(dateBox(), "10/03/2026");
    expect(timeBox()).toHaveValue("15:30");
    await waitFor(() => expect(screen.queryByText("Informe a hora da compra.")).not.toBeInTheDocument());
  });

  it("stays usable while the date and the time are typed key by key and cleared", async () => {
    setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    for (const key of ["{Backspace}", "0", "9", "0", "3", "2", "0", "2", "6"]) {
      if (key === "{Backspace}") await userEvent.clear(dateBox());
      else await userEvent.type(dateBox(), key);
      expect(dateBox()).toBeInTheDocument();
    }
    expect(dateBox()).toHaveValue("09/03/2026");
    for (const key of ["1", "1", "0", "0"]) {
      await userEvent.type(timeBox(), key);
      expect(timeBox()).toBeInTheDocument();
    }
    expect(timeBox()).toHaveValue("11:00");
    await userEvent.clear(timeBox());
    await userEvent.clear(dateBox());
    expect(timeBox()).toHaveValue("");
    expect(dateBox()).toHaveValue("");
    expect(screen.getByText("Informe a data e a hora para ver a lousa.")).toBeInTheDocument();
  });

  it("warns when no lousa was in effect at the time typed (AC-15)", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await retype(timeBox(), "07:00");
    expect(await screen.findByText("Não há lousa de Soja em vigor nesse momento.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Lançar lousa" })).toBeInTheDocument();
    await submit();
    expect(await screen.findByText("Lance a lousa ou mude a data ou a hora.")).toBeInTheDocument();
    expect(bodies).toHaveLength(0);
    await retype(timeBox(), "11:00");
    expect(await boardPriceLine()).toContain("R$ 120,00 · em vigor às 11:00");
    expect(screen.queryByText("Lance a lousa ou mude a data ou a hora.")).not.toBeInTheDocument();
  });

  it("reads the lousas again when the one sent is not in effect, and waits for a new try (AC-15)", async () => {
    const message = "Essa lousa não estava em vigor nesse horário para este produto.";
    const world = setup([{ code: "board_price_not_in_effect", message }]);
    renderPage(<PurchaseFormPage />);
    await fill();
    expect(await boardPriceLine()).toContain("R$ 121,50");
    world.prices = [newest, afternoon, morning];
    vi.setSystemTime(NOW + 120_000);
    await submit();
    expect(await screen.findByText(message)).toBeInTheDocument();
    await waitFor(async () => expect(await boardPriceLine()).toContain("R$ 123,00"));
    expect(screen.getByText(message)).toBeInTheDocument();
    expect(screen.getByText("Confira o preço e envie de novo.")).toBeInTheDocument();
    expect(world.bodies).toHaveLength(1);
    await submit();
    await waitFor(() => expect(world.bodies).toHaveLength(2));
    expect(world.bodies[1]).toMatchObject({ spot_price: { board_price_id: "bp-newest" } });
  });

  it("sends the same instant and the same lousa again after a lost answer", async () => {
    const world = setup(["lost"]);
    const { queryClient } = renderPage(<PurchaseFormPage />);
    await fill();
    await boardPriceLine();
    await submit();
    expect(await screen.findByText(/^Não recebemos a resposta do servidor/)).toBeInTheDocument();
    vi.setSystemTime(NOW + 600_000);
    world.prices = [newest, afternoon, morning];
    await act(() => queryClient.invalidateQueries({ queryKey: boardPriceKeys.all }));
    expect(timeBox()).toHaveValue("15:30");
    expect(await boardPriceLine()).toContain("R$ 121,50 · em vigor às 15:30");
    await submit();
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(world.bodies).toHaveLength(2);
    expect(world.bodies[1]).toEqual(world.bodies[0]);
  });

  it("sends the same instant when a negative balance is confirmed later", async () => {
    const { bodies } = setup([{ code: "negative_balance_unconfirmed", message: "O saldo dele fica negativo." }]);
    renderPage(<PurchaseFormPage />);
    await fill();
    await boardPriceLine();
    await submit();
    const confirm = await screen.findByRole("button", { name: "Lançar assim" });
    vi.setSystemTime(NOW + 90_000);
    await userEvent.click(confirm);
    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[0]?.purchased_at).toMatch(/^2026-03-10T15:30:2\d/);
    expect(bodies[1]).toEqual({ ...bodies[0], confirm_negative_balance: true });
  });

  it("releases the instant of a lost answer when the time is typed", async () => {
    const world = setup(["lost"]);
    renderPage(<PurchaseFormPage />);
    await fill();
    await boardPriceLine();
    await submit();
    await screen.findByText(/^Não recebemos a resposta do servidor/);
    await retype(timeBox(), "11:00");
    expect(await boardPriceLine()).toContain("R$ 120,00 · em vigor às 11:00");
    await submit();
    await waitFor(() => expect(world.bodies).toHaveLength(2));
    expect(world.bodies[1]).toMatchObject({
      purchased_on: "2026-03-10",
      purchased_at: "2026-03-10T11:00:00-03:00",
      spot_price: { board_price_id: "bp-morning" },
    });
  });

  it("puts a moment the API refuses under the time, and speaks of the clock only when it was not typed", async () => {
    const message = "A data e a hora da compra não podem estar no futuro.";
    const refusal = { code: "invalid", message, field: "purchased_at" };
    const hint = "Confira o relógio deste aparelho ou digite a hora da compra.";
    setup([refusal, refusal]);
    renderPage(<PurchaseFormPage />);
    await fill();
    await boardPriceLine();
    await submit();
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.getByText(hint)).toBeInTheDocument();
    await waitFor(() => expect(timeBox()).toHaveFocus());
    await retype(timeBox(), "15:00");
    await submit();
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.queryByText(hint)).not.toBeInTheDocument();
  });

  it("never carries a typed time to the next purchase", async () => {
    const { bodies } = setup();
    renderPage(<PurchaseFormPage />);
    await fill();
    await retype(timeBox(), "11:00");
    await boardPriceLine();
    await userEvent.click(screen.getAllByRole("button", { name: "Registrar e adicionar outra" })[0] as HTMLElement);
    await screen.findByText("Compra registrada. Formulário limpo.");
    expect(bodies[0]).toMatchObject({ purchased_at: "2026-03-10T11:00:00-03:00" });
    expect(dateBox()).toHaveValue("10/03/2026");
    expect(timeBox()).toHaveValue("15:30");
  });

  it("asks for the time of a purchase of a contract with a fixed price too", async () => {
    const { bodies } = setup();
    const contract = aContract({ pricing: "fixed", price_per_sack: 6_000 });
    serveContracts(() => [contract]);
    serveContract(() => contract);
    renderPage(<PurchaseFormPage />, { searchParams: `?contrato=${CONTRACT_ID}` });
    await userEvent.type(await screen.findByRole("textbox", { name: "Quantidade" }), "100");
    await retype(timeBox(), "11:00");
    expect(screen.queryByText(/^Lousa usada/)).not.toBeInTheDocument();
    await answerNote();
    await submit();
    await waitFor(() => expect(bodies).toHaveLength(1));
    expect(bodies[0]).toMatchObject({ purchased_at: "2026-03-10T11:00:00-03:00", contract: { contract_id: CONTRACT_ID } });
  });
});
