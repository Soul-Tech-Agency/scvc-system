import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMovement } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import type { InputPurchase } from "../api/input-purchases";
import { INPUT_PURCHASE_ID, REQUEST_EXPENSE, anInputPurchase } from "../test/factories";
import { renderPage, serveInputPurchase, serveInputPurchases, serveMovements } from "../test/helpers";
import { InputPurchasePage } from "./input-purchase-page";
import { InputPurchasesPage } from "./input-purchases-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const asks = vi.hoisted(() => ({ value: true }));
vi.mock("@/lib/records/movements", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/records/movements")>()),
  get INPUT_PURCHASE_UNDO_ASKS_REASON() {
    return asks.value;
  },
}));

const entry = aMovement({
  id: "01960000-0000-7000-8000-000000000301",
  kind: "entry",
  origin: "input_purchase",
  origin_id: INPUT_PURCHASE_ID,
  transfer_purpose: null,
});
const undone = { at: "2027-04-06T13:00:00Z", by_name: "Maria", reason: "Nota errada.\nLançar de novo." };

beforeEach(() => {
  resetNavigation();
  asks.value = true;
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
    ),
  );
});

describe("InputPurchasePage, who undid it, when, and why", () => {
  it.each<[string, Partial<InputPurchase>, string]>([
    ["a person", { undone }, "Estornada por Maria em 06/04/2027: Nota errada. Lançar de novo."],
    ["a key", { undone: { ...undone, by_name: null } }, "Estornada em 06/04/2027: Nota errada. Lançar de novo."],
    ["a person who gave no reason", { undone: { ...undone, reason: null } }, "Estornada por Maria em 06/04/2027."],
  ])("names %s", async (_, overrides, text) => {
    serveMovements(() => [{ ...entry, reversed_by_id: "r1" }]);
    serveInputPurchase(() => anInputPurchase({ status: "canceled", ...overrides }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText(/^Estornada (por|em) /)).toHaveTextContent(text);
    expect(screen.getByText(/As entradas dela foram estornadas no estoque\.$/)).toBeInTheDocument();
  });

  it("says nothing more of one undone before, and that nothing had entered of one that never came", async () => {
    serveMovements(() => []);
    serveInputPurchase(() => anInputPurchase({ status: "canceled" }));
    const old = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText(/As entradas dela foram estornadas no estoque\.$/)).toBeInTheDocument();
    expect(screen.queryByText(/^Estornada (por|em) /)).not.toBeInTheDocument();
    old.unmount();

    serveInputPurchase(() => anInputPurchase({ status: "canceled", awaits_delivery: true, receipts: [], undone }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText(/Nada dela tinha entrado no estoque\.$/)).toBeInTheDocument();
  });

  it("offers nothing and reads again while the undo isn't finished", async () => {
    let reads = 0;
    serveMovements(() => [{ ...entry, reversed_by_id: "r1" }]);
    serveInputPurchase(() => {
      reads += 1;
      return anInputPurchase({ status: reads > 1 ? "canceled" : "registered", delivery: null, undone });
    });
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Registrada" })).toBeInTheDocument();
    expect(screen.getByText(/^Estornada por Maria/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar compra" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Aguardando o estoque/)).not.toBeInTheDocument();
    expect(
      await screen.findByRole("heading", { level: 2, name: "Situação: Cancelada" }, { timeout: 8_000 }),
    ).toBeInTheDocument();
  });
});

describe("InputPurchasePage, the estorno with a reason", () => {
  it("says what goes with the purchase and sends the reason for the whole of it", async () => {
    let reversed = false;
    const bodies: unknown[] = [];
    const info = vi.spyOn(notify, "info");
    serveMovements(() => [{ ...entry, reversed_by_id: reversed ? "r1" : null }]);
    serveInputPurchase(() =>
      anInputPurchase({
        ...REQUEST_EXPENSE,
        freight_id: "f1",
        freight_value: 100_000,
        ...(reversed ? { status: "canceled" as const, undone } : {}),
      }),
    );
    server.use(
      http.post("/movements/{id}/reverse", async ({ request, response }) => {
        bodies.push(await request.json());
        reversed = true;
        return response(200).json({ negative_balances: [], data: { ...entry, reversed_by_id: "r1" } });
      }),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText(/a conta a pagar fica “Estornada”\. Depois registre de novo\./)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Estornar compra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" });
    expect(dialog).toHaveTextContent(
      "O frete é removido e a conta dele também fica “Estornada”. O pedido 012/2026 volta para “Falta lançar”.",
    );
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Nota errada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Situação: Cancelada" })).toHaveFocus(),
    );
    expect(bodies).toEqual([{ reason: "Nota errada", scope: "purchase" }]);
    expect(info).not.toHaveBeenCalled();
  });

  it("keeps today's texts and asks for no reason with the switch off", async () => {
    asks.value = false;
    serveMovements(() => [entry]);
    serveInputPurchase(() => anInputPurchase({ freight_id: "f1", freight_value: 100_000 }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText(/as entradas dela saem do estoque juntas/)).toBeInTheDocument();
    await userEvent.click(await screen.findByRole("button", { name: "Estornar compra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" });
    expect(dialog).toHaveTextContent("Todas as entradas desta compra de insumos são estornadas juntas.");
    expect(dialog).not.toHaveTextContent("O frete é removido");
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
  });
});

describe("InputPurchasesPage, a purchase already undone", () => {
  it.each([
    ["offers the estorno of one that stands", null, true],
    ["offers no estorno while the financeiro hasn't canceled it", undone, false],
  ])("%s", async (_, undo, offered) => {
    serveInputPurchases(() => [anInputPurchase({ undone: undo })]);
    renderPage(<InputPurchasesPage />);
    await userEvent.click(
      await screen.findByRole("button", { name: "Ações da compra de insumos de Posto Boa Estrada" }),
    );
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Estornar compra" }) !== null).toBe(offered);
  });
});
