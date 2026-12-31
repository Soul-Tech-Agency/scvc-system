import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMovement } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { renderPage, serveFinanceWithoutSettlements } from "../test/helpers";
import { MovementPage } from "./movement-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });

const asks = vi.hoisted(() => ({ value: true }));
vi.mock("@/lib/records/movements", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/records/movements")>()),
  get INPUT_PURCHASE_UNDO_ASKS_REASON() {
    return asks.value;
  },
}));

const entry = aMovement({
  id: "m5",
  kind: "entry",
  origin: "input_purchase",
  origin_id: "ip1",
  transfer_purpose: null,
  occurred_at: "2027-04-05T15:00:00Z",
});

beforeEach(() => {
  resetNavigation();
  serveFinanceWithoutSettlements();
  asks.value = true;
});

describe("MovementPage, the entry of a purchase of supplies", () => {
  it.each([
    ["the receipt that brought it", "r1", "Estornar o recebimento de 05/04/2027?", "receipt"],
    ["the whole purchase, without a receipt", null, "Estornar a compra de insumos?", "purchase"],
  ])("undoes %s", async (_, input_receipt_id, name, scope) => {
    const bodies: unknown[] = [];
    server.use(
      http.get("/movements/{id}", ({ response }) => response(200).json({ data: { ...entry, input_receipt_id } })),
      http.post("/movements/{id}/reverse", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ negative_balances: [], data: { ...entry, input_receipt_id, reversed_by_id: "x1" } });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<MovementPage id="m5" />);
    await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
    const dialog = await screen.findByRole("alertdialog", { name });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Veio trocado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(success).toHaveBeenCalled());
    expect(bodies).toEqual([{ reason: "Veio trocado", scope }]);
  });

  it("asks nothing and sends no body with the switch off", async () => {
    asks.value = false;
    const bodies: string[] = [];
    server.use(
      http.get("/movements/{id}", ({ response }) => response(200).json({ data: entry })),
      http.post("/movements/{id}/reverse", async ({ request, response }) => {
        bodies.push(await request.text());
        return response(200).json({ negative_balances: [], data: { ...entry, reversed_by_id: "x1" } });
      }),
    );
    renderPage(<MovementPage id="m5" />);
    await userEvent.click(await screen.findByRole("button", { name: "Estornar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" });
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(bodies).toEqual([""]));
  });
});
