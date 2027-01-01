import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { INPUT_PURCHASE_ID, anInputPurchase } from "../test/factories";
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

const waiting = anInputPurchase({ awaits_delivery: true, delivery: "awaiting", receipts: [], version: 3 });
const canceled = anInputPurchase({
  ...waiting,
  status: "canceled",
  delivery: null,
  version: 4,
  undone: { at: "2027-04-06T13:00:00Z", by_name: "Maria", reason: "Nota errada" },
});

beforeEach(() => {
  resetNavigation();
  asks.value = true;
  serveMovements(() => []);
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
    ),
  );
});

async function openDialog() {
  await userEvent.click(await screen.findByRole("button", { name: "Estornar compra" }));
  return screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" });
}

describe("a purchase of supplies with nothing in the stock", () => {
  it("is undone by its version, with the reason", async () => {
    let done = false;
    const bodies: unknown[] = [];
    serveInputPurchase(() => (done ? canceled : waiting));
    server.use(
      http.post("/input-purchases/{id}/undo", async ({ request, response }) => {
        bodies.push(await request.json());
        done = true;
        return response(200).json({ data: canceled });
      }),
    );
    const success = vi.spyOn(notify, "success");
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    expect(dialog).toHaveTextContent("Nada desta compra entrou no estoque. A conta a pagar fica “Estornada”.");
    expect(dialog).not.toHaveTextContent("Tudo o que esta compra trouxe");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Nota errada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Compra de insumos estornada."));
    expect(bodies).toEqual([{ reason: "Nota errada", version: 3 }]);
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Situação: Cancelada" })).toHaveFocus(),
    );
    expect(screen.getByText("Estornada por Maria em 06/04/2027: Nota errada")).toBeInTheDocument();
  });

  it("reads the purchase again when it changed, and keeps the reason", async () => {
    let version = 3;
    const bodies: unknown[] = [];
    serveInputPurchase(() => ({ ...waiting, version }));
    server.use(
      http.post("/input-purchases/{id}/undo", async ({ request, response }) => {
        bodies.push(await request.json());
        version = 5;
        return response(409).json(errorBody("conflict", "O registro mudou."));
      }),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const dialog = await openDialog();
    const field = within(dialog).getByRole("textbox", { name: "Motivo do estorno" });
    await userEvent.type(field, "Nota errada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    expect(await within(dialog).findByText("Esta compra mudou desde que você abriu. Atualize e tente de novo.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(field).toHaveValue("Nota errada");
    await waitFor(async () => {
      await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
      expect(bodies.at(-1)).toEqual({ reason: "Nota errada", version: 5 });
    });
  });

  it.each([
    ["for who doesn't read the movements", true, restrictedTo("input_purchase:read", "movement:create")],
    ["with the switch off", false, undefined],
  ])("offers nothing %s", async (_, on, membership) => {
    asks.value = on;
    serveInputPurchase(() => waiting);
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership });
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Registrada" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar compra" })).not.toBeInTheDocument();
  });

  it("isn't offered while the stock still owes the entries of one that already came", async () => {
    const info = vi.spyOn(notify, "info");
    const arrived = anInputPurchase({ awaits_delivery: false, delivery: "received", version: 3 });
    serveInputPurchase(() => arrived);
    serveInputPurchases(() => [arrived]);
    const page = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText(/^Aguardando o estoque/)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar compra" })).not.toBeInTheDocument();
    page.unmount();

    renderPage(<InputPurchasesPage />);
    await userEvent.click(
      await screen.findByRole("button", { name: "Ações da compra de insumos de Posto Boa Estrada" }),
    );
    await userEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Estornar compra" }));
    await waitFor(() => expect(info).toHaveBeenCalledWith(expect.stringMatching(/^Aguardando o estoque/)));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("is undone from the list with the version of its page", async () => {
    const bodies: unknown[] = [];
    serveInputPurchases(() => [{ ...waiting, version: 2 }]);
    serveInputPurchase(() => waiting);
    server.use(
      http.post("/input-purchases/{id}/undo", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: canceled });
      }),
    );
    renderPage(<InputPurchasesPage />);
    await userEvent.click(
      await screen.findByRole("button", { name: "Ações da compra de insumos de Posto Boa Estrada" }),
    );
    await userEvent.click(within(await screen.findByRole("menu")).getByRole("menuitem", { name: "Estornar compra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Nota errada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(bodies).toEqual([{ reason: "Nota errada", version: 3 }]));
  });
});
