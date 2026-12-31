import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aMovement, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import type { InputPurchase } from "../api/input-purchases";
import type { InputReceipt } from "../lib/input-delivery";
import { INPUT_PURCHASE_ID, anInputPurchase, anInputPurchaseItem, someSettings } from "../test/factories";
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

const RECEIVER = restrictedTo("input_receipt:create");
const FERTILIZER = "01960000-0000-7000-8000-0000000003a1";

const receipt: InputReceipt = {
  id: "receipt-1",
  received_on: "2027-03-05",
  received_by_name: "Maria",
  created_at: "2027-03-05T13:00:00Z",
  excess_reason: null,
  items: [{ line: 1, quantity: 1_000_000, excess: 0, cost: 400_000 }],
};
const entry = aMovement({
  id: "01960000-0000-7000-8000-000000000301",
  kind: "entry",
  origin: "input_purchase",
  origin_id: INPUT_PURCHASE_ID,
  transfer_purpose: null,
  input_receipt_id: receipt.id,
});

function waiting(overrides: Partial<InputPurchase> = {}): InputPurchase {
  return anInputPurchase({
    awaits_delivery: true,
    delivery: "partial",
    version: 3,
    items: [
      anInputPurchaseItem({
        line: 1,
        product_id: FERTILIZER,
        product_name: "Adubo Exemplo",
        product_unit: "kilogram",
        quantity: 3_000_000,
        received_quantity: 1_000_000,
        missing_quantity: 2_000_000,
      }),
    ],
    receipts: [receipt],
    ...overrides,
  });
}

function serveSwitch(active: boolean | undefined) {
  server.use(
    http.get("/finance/settings", ({ response }) =>
      response.untyped(
        Response.json({ data: { ...someSettings(), ...(active === undefined ? {} : { input_receipts_active: active }) } }),
      ),
    ),
  );
}

async function delivery() {
  return screen.findByRole("region", { name: "Entrega" });
}

beforeEach(() => {
  resetNavigation();
  asks.value = true;
  serveSwitch(true);
  serveMovements(() => [entry]);
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
    ),
  );
});

describe("InputPurchasePage, what came", () => {
  it("shows what was bought, what came, what is missing, and each receipt", async () => {
    serveInputPurchase(() => waiting());
    const { container } = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const section = await delivery();
    expect(section).toHaveTextContent("Comprado 3.000 kg · Recebido 1.000 kg");
    expect(section).toHaveTextContent("Falta receber: 2.000 kg");
    const receipts = within(section).getByRole("list", { name: "Recebimentos" });
    expect(receipts).toHaveTextContent("05/03/2027 · Maria");
    expect(receipts).toHaveTextContent("Adubo Exemplo: 1.000 kg");
    expect(section).not.toHaveTextContent("R$");
    expect(section).not.toHaveTextContent("Aguardando o estoque");
    expect(await seriousAxeViolations(container)).toEqual([]);
  });

  it("says that nothing came, and tells two lines of one product apart", async () => {
    const line = { product_id: FERTILIZER, product_name: "Adubo Exemplo", received_quantity: 0 };
    serveInputPurchase(() =>
      waiting({
        delivery: "awaiting",
        receipts: [],
        items: [anInputPurchaseItem({ ...line, line: 1 }), anInputPurchaseItem({ ...line, line: 2 })],
      }),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const section = await delivery();
    expect(within(section).getByText("Nada foi recebido ainda.")).toBeInTheDocument();
    expect(within(section).getByText("Adubo Exemplo, item 1")).toBeInTheDocument();
    expect(within(section).getByText("Adubo Exemplo, item 2")).toBeInTheDocument();
  });

  it("shows the excess with its reason, and who undid a receipt", async () => {
    const more = {
      ...receipt,
      excess_reason: "Veio um saco a mais.",
      items: [{ line: 1, quantity: 1_050_000, excess: 50_000, cost: 400_000 }],
    };
    const refused = {
      ...receipt,
      id: "receipt-2",
      undone: {
        at: "2027-03-06T13:00:00Z",
        by_name: null,
        reason: "O estoque não pôde dar entrada neste recebimento.",
      },
    };
    serveInputPurchase(() => waiting({ receipts: [more, refused] }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const section = await delivery();
    expect(section).toHaveTextContent("A mais: 50 kg. Motivo: Veio um saco a mais.");
    expect(section).toHaveTextContent(
      "Estornado em 06/03/2027: O estoque não pôde dar entrada neste recebimento.",
    );
    expect(within(section).getAllByRole("button", { name: /^Estornar recebimento/ })).toHaveLength(1);
  });

  it("gives a receipt undone with its purchase the purchase's reason", async () => {
    const undone = { at: "2027-04-06T13:00:00Z", by_name: "Maria", reason: "Nota errada." };
    serveInputPurchase(() =>
      waiting({
        status: "canceled",
        delivery: null,
        undone,
        receipts: [{ ...receipt, undone: { ...undone, reason: null } }],
      }),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const section = await delivery();
    expect(section).toHaveTextContent("Estornado por Maria em 06/04/2027: Nota errada.");
    expect(within(section).queryByRole("button")).not.toBeInTheDocument();
  });

  it("waits for the stock, with no button, and reads again until the entry exists", async () => {
    let reads = 0;
    serveMovements(() => {
      reads += 1;
      return reads > 1 ? [entry] : [];
    });
    serveInputPurchase(() => waiting());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const section = await delivery();
    expect(within(section).getByText("Aguardando o estoque")).toBeInTheDocument();
    expect(within(section).queryByRole("button", { name: /^Estornar recebimento/ })).not.toBeInTheDocument();
    expect(
      await within(section).findByRole("button", { name: /^Estornar recebimento/ }, { timeout: 8_000 }),
    ).toBeInTheDocument();
    expect(within(section).queryByText("Aguardando o estoque")).not.toBeInTheDocument();
  });

  it.each([
    ["is off", false],
    ["isn't known to the server", undefined],
  ])("keeps what is missing of a purchase that waits when the switch %s", async (_, active) => {
    serveSwitch(active);
    serveInputPurchase(() => waiting());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await delivery()).toHaveTextContent("Falta receber: 2.000 kg");
  });

  it("isn't there on a purchase that entered at its register", async () => {
    serveInputPurchase(() => waiting({ awaits_delivery: false, delivery: "received" }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText(/^A compra está registrada/)).toBeInTheDocument();
    expect(screen.queryByRole("region", { name: "Entrega" })).not.toBeInTheDocument();
  });
});

describe("InputPurchasePage, what will not come", () => {
  const closing = {
    id: "closing-1",
    line: 1,
    quantity: 2_000_000,
    cost: 800_000,
    reason: "O fornecedor não tem mais.",
    closed_by_name: "Maria",
    closed_at: "2027-04-10T13:00:00Z",
  };
  const closed = (overrides: Partial<InputPurchase> = {}) =>
    waiting({
      delivery: "received_with_difference",
      items: [{ ...waiting().items[0], missing_quantity: 0, closed_quantity: 2_000_000 }],
      closings: [closing],
      ...overrides,
    });

  it("shows how much, who closed it, when, and why, with the value for who sees prices", async () => {
    serveInputPurchase(() => closed());
    const { unmount } = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const list = await screen.findByRole("list", { name: "O que não veio de Adubo Exemplo" });
    expect(list).toHaveTextContent("Não veio: 2.000 kg, R$ 8.000,00");
    expect(list).toHaveTextContent("Encerrado por Maria em 10/04/2027: O fornecedor não tem mais.");
    unmount();

    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership: RECEIVER });
    expect(await screen.findByRole("list", { name: "O que não veio de Adubo Exemplo" })).toHaveTextContent(
      "Não veio: 2.000 kg",
    );
    expect(document.body).not.toHaveTextContent("R$");
  });

  it("keeps a reopened closing in the list", async () => {
    const reopened = { at: "2027-04-11T13:00:00Z", by_name: "João", reason: "Chegou depois." };
    serveInputPurchase(() => waiting({ closings: [{ ...closing, reopened }] }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    const section = await delivery();
    expect(section).toHaveTextContent("Encerrado por Maria em 10/04/2027");
    expect(section).toHaveTextContent("Estornado por João em 11/04/2027: Chegou depois.");
    expect(section).toHaveTextContent("Falta receber: 2.000 kg");
  });

  it("doesn't wait for the stock when nothing will come", async () => {
    serveMovements(() => []);
    serveInputPurchase(() => closed({ delivery: "not_received", receipts: [] }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByText("Não recebida.")).toBeInTheDocument();
    expect(screen.queryByText(/Aguardando o estoque/)).not.toBeInTheDocument();
  });
});

describe("InputPurchasePage, undo one receipt", () => {
  it("sends the reason for that receipt only, and goes back to the status", async () => {
    let undone = false;
    const bodies: unknown[] = [];
    const success = vi.spyOn(notify, "success");
    serveMovements(() => [{ ...entry, reversed_by_id: undone ? "r1" : null }]);
    serveInputPurchase(() =>
      waiting(
        undone
          ? {
              delivery: "awaiting",
              receipts: [
                { ...receipt, undone: { at: "2027-03-06T13:00:00Z", by_name: "Maria", reason: "Era de outra compra." } },
              ],
            }
          : {},
      ),
    );
    server.use(
      http.post("/movements/{id}/reverse", async ({ request, response }) => {
        bodies.push(await request.json());
        undone = true;
        return response(200).json({ negative_balances: [], data: { ...entry, reversed_by_id: "r1" } });
      }),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Estornar recebimento de 05/03/2027" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar o recebimento de 05/03/2027?" });
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Era de outra compra.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Recebimento estornado."));
    expect(bodies).toEqual([{ reason: "Era de outra compra.", scope: "receipt" }]);
    expect(await screen.findByText(/^Estornado por Maria em 06\/03\/2027/)).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 2, name: "Situação: Registrada" })).toHaveFocus(),
    );
  });

  it.each([
    ["without the permission to undo", restrictedTo("input_purchase:read", "movement:read"), true],
    ["without reading the movements", restrictedTo("input_purchase:read", "movement:create"), true],
    ["while the undo of one receipt is off", undefined, false],
  ])("has no button %s", async (_, membership, on) => {
    asks.value = on;
    serveInputPurchase(() => waiting());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership });
    const section = await delivery();
    expect(within(section).getByText("05/03/2027 · Maria")).toBeInTheDocument();
    expect(within(section).queryByRole("button", { name: /^Estornar/ })).not.toBeInTheDocument();
  });
});

describe("The purchases of who only receives", () => {
  it.each([360, 1280])("shows the purchase with no value and asks for nothing refused, at %i px", async (width) => {
    setViewportWidth(width);
    const refused: string[] = [];
    const refuse = (path: string) => {
      refused.push(path);
      return errorBody("forbidden", "Você não tem permissão para fazer isso.");
    };
    server.use(
      http.get("/invoices", ({ response }) => response(403).json(refuse("/invoices"))),
      http.get("/movements", ({ response }) => response(403).json(refuse("/movements"))),
    );
    serveInputPurchase(() => waiting({ freight_value: 100_000, purchase_request_id: "p1", purchase_request_number: "012/2026" }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership: RECEIVER });
    const section = await delivery();
    expect(within(section).getByText("05/03/2027 · Maria")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Situação: Registrada" })).toBeInTheDocument();
    expect(screen.getByRole(width === 360 ? "list" : "table", { name: "Itens da compra" })).toHaveTextContent("3.000 kg");
    expect(document.body).not.toHaveTextContent("R$");
    for (const hidden of ["Custo total", "Custo por unidade", "Categoria", "Frete", "012/2026", "Como corrigir", "conta a pagar"]) {
      expect(document.body).not.toHaveTextContent(hidden);
    }
    expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
    expect(refused).toEqual([]);
  });

  it.each([
    ["received", {}, "Recebida."],
    ["canceled", { status: "canceled", delivery: null, undone: { at: "2027-04-06T13:00:00Z", by_name: "Maria", reason: null } }, "Estornada por Maria em 06/04/2027."],
  ] as const)("says that it was %s", async (_, overrides, text) => {
    serveInputPurchase(() => waiting({ delivery: "received", ...overrides }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership: RECEIVER });
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it.each([360, 1280])("lists them with no total, at %i px", async (width) => {
    setViewportWidth(width);
    serveInputPurchases(() => [waiting()]);
    renderPage(<InputPurchasesPage />, { membership: RECEIVER });
    expect((await screen.findAllByText("Adubo Exemplo")).length).toBeGreaterThan(0);
    expect(document.body).not.toHaveTextContent("R$");
    expect(screen.queryByRole("columnheader", { name: "Total" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ações da compra de insumos de Posto Boa Estrada" }));
    expect(within(await screen.findByRole("menu")).getAllByRole("menuitem")).toHaveLength(1);
  });

  it.each([
    ["the page", <InputPurchasePage key="page" id={INPUT_PURCHASE_ID} />],
    ["the list", <InputPurchasesPage key="list" />],
  ])("closes %s while the switch is off", async (_, page) => {
    serveSwitch(false);
    let reads = 0;
    serveInputPurchase(() => {
      reads += 1;
      return waiting();
    });
    serveInputPurchases(() => {
      reads += 1;
      return [waiting()];
    });
    renderPage(page, { membership: RECEIVER });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(reads).toBe(0);
  });
});
