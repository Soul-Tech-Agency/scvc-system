import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { aMovement, aMovementLine, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { InputPurchase } from "../api/input-purchases";
import {
  INPUT_PURCHASE_ID,
  REQUEST_EXPENSE,
  TITLE_ID,
  anInputPurchase,
  anInputPurchaseItem,
} from "../test/factories";
import { renderPage, serveInputPurchase, serveMovements } from "../test/helpers";
import { InputPurchasePage } from "./input-purchase-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const entry = aMovement({
  id: "01960000-0000-7000-8000-000000000301",
  kind: "entry",
  origin: "input_purchase",
  origin_id: INPUT_PURCHASE_ID,
  transfer_purpose: null,
  lines: [aMovementLine({ product_name: "Diesel S10", quantity: 2_000_000 })],
});

const NOTE_ID = "01960000-0000-7000-8000-0000000000d8";
const fromNote = anInputPurchase({
  invoice_number: "5120",
  fiscal_note: { invoice_id: NOTE_ID, number: "5120" },
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

function serveNoInvoices() {
  server.use(
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
    ),
  );
}

describe("InputPurchasePage", () => {
  it("shows a registered purchase whose entries the stock already made", async () => {
    serveNoInvoices();
    serveInputPurchase(() => anInputPurchase());
    serveMovements(() => [entry]);
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Compra de insumos" })).toBeInTheDocument();
    expect(screen.getByText("Posto Boa Estrada · 14/10/2026 · NF 123456")).toBeInTheDocument();
    const block = await screen.findByRole("heading", { level: 2, name: "Situação: Registrada" });
    expect(block).toBeInTheDocument();
    expect(
      plain(screen.getByText(/^A compra está registrada/)),
    ).toBe("A compra está registrada: R$ 12.000,00 a pagar a Posto Boa Estrada. O estoque registrou as entradas.");
    expect(screen.getAllByRole("link", { name: "Ver a conta a pagar" })[0]).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    const items = screen.getByRole("table", { name: "Itens da compra" });
    expect(plain(within(items).getByText(/^2\.000/))).toBe("2.000 L");
    expect(plain(within(items).getByText(/\/ L$/))).toBe("R$ 6,00 / L");
    expect(screen.getByRole("heading", { level: 2, name: "Notas fiscais" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Estornar compra" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Editar a conta" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}/editar`,
    );
  });

  it("shows the freight, in the nota or of a carrier, and the cost with its share", async () => {
    serveNoInvoices();
    serveMovements(() => [entry]);
    const items = [anInputPurchaseItem({ stock_cost: 1_300_000 })];
    serveInputPurchase(() => anInputPurchase({ total: 1_300_000, freight_value: 100_000, items }));
    const { unmount } = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    const table = await screen.findByRole("table", { name: "Itens da compra" });
    expect(plain(within(table).getByRole("row", { name: /^Frete/ }))).toBe("FreteR$ 1.000,00");
    expect(plain(within(table).getByRole("row", { name: /^Total/ }))).toBe("TotalR$ 13.000,00");
    expect(plain(within(table).getByText(/\/ L$/))).toBe("R$ 6,50 / L");
    expect(screen.getByText(/na mesma nota/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver o frete" })).not.toBeInTheDocument();
    unmount();

    serveInputPurchase(() => anInputPurchase({ freight_value: 100_000, freight_id: "f1", items }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByRole("link", { name: "Ver o frete" })).toHaveAttribute("href", "/financeiro/fretes/f1");
    expect(screen.getByText(/de uma transportadora/)).toBeInTheDocument();
    expect(screen.queryByRole("row", { name: /^Frete/ })).not.toBeInTheDocument();
  });

  it.each([
    ["table", 1280],
    ["list", 360],
  ] as const)("reads a seed also by its whole packages, in the %s", async (role, width) => {
    setViewportWidth(width);
    serveNoInvoices();
    serveMovements(() => [entry]);
    const seed = (product_name: string, quantity: number, package_grams: number | null) =>
      anInputPurchaseItem({ product_id: product_name, product_name, product_category: "seed", product_unit: "kilogram", quantity, package_grams });
    serveInputPurchase(() =>
      anInputPurchase({
        items: [
          seed("Semente A", 800_000, 20_000),
          seed("Semente B", 25_000, 25_000),
          seed("Semente C", 310_000, 20_000),
          seed("Semente D", 800_000, null),
        ],
      }),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    const items = await screen.findByRole(role, { name: "Itens da compra" });
    const read = (name: string) =>
      plain(within(items).getByRole("link", { name }).closest<HTMLElement>("tr, li")!);
    expect(read("Semente A")).toContain("800 kg (40 embalagens de 20 kg)");
    expect(read("Semente B")).toContain("25 kg (1 embalagem de 25 kg)");
    expect(read("Semente C")).toContain("310 kg");
    expect(read("Semente D")).toContain("800 kg");
    expect(within(items).getAllByText(/embalage/)).toHaveLength(2);
  });

  it("leads to the note it was opened from, and waits for its link (#184, AC-9)", async () => {
    serveNoInvoices();
    serveMovements(() => [entry]);
    serveInputPurchase(() => fromNote);
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    expect(await screen.findByText("Ligando a nota 5120…")).toBeInTheDocument();
    expect(screen.queryByText("Nenhuma nota anexada a esta compra.")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "5120" })).toHaveAttribute("href", `/fiscal/notas/${NOTE_ID}`);
  });

  it("shows the number as text when the server doesn't tell the note", async () => {
    serveNoInvoices();
    serveMovements(() => [entry]);
    serveInputPurchase(() => ({ ...fromNote, fiscal_note: null }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    expect(await screen.findByText("Nenhuma nota anexada a esta compra.")).toBeInTheDocument();
    expect(screen.getByText("5120")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "5120" })).not.toBeInTheDocument();
  });

  it("doesn't wait for the note of a canceled purchase", async () => {
    serveNoInvoices();
    serveMovements(() => [{ ...entry, reversed_by_id: "r1" }]);
    serveInputPurchase(() => ({ ...fromNote, status: "canceled" }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    expect(await screen.findByText("Nenhuma nota anexada a esta compra.")).toBeInTheDocument();
    expect(screen.queryByText(/^Ligando a nota/)).not.toBeInTheDocument();
  });

  it.each([
    ["says in the estorno that the note is free again", false],
    ["says nothing of the note, which stays, when the bill has a payment", true],
  ])("%s (#184, AC-15)", async (_case, settled) => {
    serveNoInvoices();
    serveMovements(() => [entry]);
    serveInputPurchase(() => ({ ...fromNote, title_has_settlements: settled }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, {
      membership: restrictedTo("input_purchase:read", "invoice:read", "movement:read", "movement:create"),
    });

    await userEvent.click(await screen.findByRole("button", { name: "Estornar compra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" });
    const freed = within(dialog).queryByText("A nota 5120 fica livre para outra compra ou conta.");
    if (settled) expect(freed).not.toBeInTheDocument();
    else expect(freed).toBeInTheDocument();
  });

  it("waits for the stock while the entries do not exist", async () => {
    serveNoInvoices();
    serveInputPurchase(() => anInputPurchase({ invoice_number: null }));
    const movements = serveMovements(() => []);
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(
      await screen.findByText(
        "Aguardando o estoque: as entradas ainda não foram registradas. Costuma levar poucos segundos.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar compra" })).not.toBeInTheDocument();
    expect(movements.queries[0]?.get("origin")).toBe("input_purchase");
    expect(movements.queries[0]?.get("origin_id")).toBe(INPUT_PURCHASE_ID);
  });

  it("leads to its purchase request, and says in the estorno that it waits for an expense again", async () => {
    serveNoInvoices();
    serveInputPurchase(() => anInputPurchase(REQUEST_EXPENSE));
    serveMovements(() => [entry]);
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByRole("link", { name: "Pedido 012/2026" })).toHaveAttribute(
      "href",
      `/comercial/compras/pedidos/${REQUEST_EXPENSE.purchase_request_id}`,
    );
    await userEvent.click(await screen.findByRole("button", { name: "Estornar compra" }));
    expect(await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" })).toHaveTextContent(
      "O pedido 012/2026 volta para “Falta lançar”.",
    );
  });

  it("says what is still to come, and doesn't wait for the stock, while nothing came", async () => {
    serveNoInvoices();
    serveMovements(() => []);
    const missing = anInputPurchaseItem({ line: 1, missing_quantity: 2_000_000 });
    serveInputPurchase(() => anInputPurchase({ awaits_delivery: true, delivery: "awaiting", items: [missing] }));
    const { unmount } = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    const sentence = await screen.findByText(/^A compra está registrada/);
    expect(plain(sentence)).toBe("A compra está registrada: R$ 12.000,00 a pagar a Posto Boa Estrada.");
    expect(plain(screen.getAllByText(/^Falta receber:/)[0])).toBe("Falta receber: 2.000 L");
    expect(screen.getAllByRole("link", { name: "Ver a conta a pagar" })[0]).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver os movimentos" })).not.toBeInTheDocument();
    expect(screen.queryByText(/Aguardando o estoque/)).not.toBeInTheDocument();
    unmount();

    const others = [
      anInputPurchaseItem({ line: 2, missing_quantity: 5_000, product_name: "Óleo Exemplo" }),
      anInputPurchaseItem({ line: 3, missing_quantity: 0, product_name: "Filtro Exemplo", product_unit: "unit" }),
    ];
    serveInputPurchase(() =>
      anInputPurchase({ awaits_delivery: true, delivery: "awaiting", items: [missing, ...others] }),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    await screen.findByText(/^A compra está registrada/);
    expect(screen.getAllByText(/^Falta receber:/).slice(0, 2).map(plain)).toEqual([
      "Falta receber: 2.000 L de Diesel S10",
      "Falta receber: 5 L de Óleo Exemplo",
    ]);
  });

  it("doesn't say that the stock has the entries when every one of them was undone", async () => {
    serveNoInvoices();
    serveMovements(() => [{ ...entry, reversed_by_id: "r1" }]);
    serveInputPurchase(() =>
      anInputPurchase({
        awaits_delivery: true,
        delivery: "awaiting",
        items: [anInputPurchaseItem({ line: 1, missing_quantity: 2_000_000 })],
      }),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    expect(plain((await screen.findAllByText(/^Falta receber:/))[0])).toBe("Falta receber: 2.000 L");
    expect(screen.queryByText(/O estoque registrou as entradas/)).not.toBeInTheDocument();
  });

  it("waits for the stock as before when an older server doesn't say whether the goods came", async () => {
    serveNoInvoices();
    serveMovements(() => []);
    const older: Partial<InputPurchase> = anInputPurchase();
    delete older.awaits_delivery;
    delete older.delivery;
    serveInputPurchase(() => older as InputPurchase);
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);

    expect(await screen.findByText(/^Aguardando o estoque/)).toBeInTheDocument();
    expect(screen.queryByText(/^Falta receber/)).not.toBeInTheDocument();
  });

  it("warns that a baixa keeps the conta when the purchase is reversed", async () => {
    serveNoInvoices();
    serveInputPurchase(() =>
      anInputPurchase({ ...REQUEST_EXPENSE, title_has_settlements: true, title_status: "partial" }),
    );
    serveMovements(() => [entry]);
    server.use(
      http.get("/titles/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(
      await screen.findByText(
        "A conta a pagar desta compra tem baixa. Estorne a baixa antes: com baixa, a compra não é desfeita.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Estornar compra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compra de insumos?" });
    expect(await within(dialog).findByText(/A conta a pagar desta compra tem baixa\./)).toBeInTheDocument();
    expect(dialog).not.toHaveTextContent("Falta lançar");
  });

  it("sends who can't reverse a baixa to who can", async () => {
    let current = anInputPurchase({ title_has_settlements: true, title_status: "partial" });
    serveInputPurchase(() => current);
    const membership = restrictedTo("input_purchase:read");
    const registered = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership });
    expect(
      await screen.findByText(
        "A conta a pagar desta compra tem baixa. Peça a quem pode estornar a baixa antes: com baixa, a compra não é desfeita.",
      ),
    ).toBeInTheDocument();
    registered.unmount();

    current = anInputPurchase({ status: "reverted" });
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership });
    expect(await screen.findByText(/Peça a quem pode estornar as baixas da conta para fechá-la\.$/)).toBeInTheDocument();
    expect(screen.getByText("Peça a quem pode estornar as baixas da conta a pagar.")).toBeInTheDocument();
  });

  it("explains a canceled and an undone purchase", async () => {
    serveNoInvoices();
    serveMovements(() => [{ ...entry, reversed_by_id: "r1" }]);
    serveInputPurchase(() => anInputPurchase({ status: "reverted" }));
    const { unmount } = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Desfeita" })).toBeInTheDocument();
    expect(screen.getByText("Estorne as baixas da conta a pagar.")).toBeInTheDocument();
    unmount();

    serveInputPurchase(() => anInputPurchase({ status: "canceled", items: [anInputPurchaseItem({ product_unit: null, product_name: null })] }));
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Cancelada" })).toBeInTheDocument();
    expect(screen.getByText("Nada a corrigir: esta compra não vale.")).toBeInTheDocument();
    expect(screen.getByText("Produto removido")).toBeInTheDocument();
    expect(screen.getByText("2.000.000 (unidade desconhecida)")).toBeInTheDocument();
  });

  it("does not claim to wait for the stock when the member may not read the movements", async () => {
    serveNoInvoices();
    serveInputPurchase(() => anInputPurchase());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, {
      membership: restrictedTo("input_purchase:read", "title:read"),
    });
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Registrada" })).toBeInTheDocument();
    expect(screen.queryByText(/Aguardando o estoque/)).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver os movimentos" })).not.toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Ver a conta a pagar" }).length).toBeGreaterThan(0);
  });

  it("sends who can't register the purchase again to who can", async () => {
    serveNoInvoices();
    serveInputPurchase(() => anInputPurchase());
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, {
      membership: restrictedTo("input_purchase:read", "movement:create"),
    });
    expect(
      await screen.findByText(/^Se digitou errado, peça a quem pode estornar a compra e registrar de novo: /),
    ).toBeInTheDocument();
  });

  it("counts Fretes: Criar in registering again a purchase with a carrier's freight", async () => {
    serveNoInvoices();
    serveInputPurchase(() => anInputPurchase({ freight_value: 100_000, freight_id: "f1" }));
    const can = ["input_purchase:read", "input_purchase:create", "movement:create", "partner:read", "product:read", "category:read"];
    const { unmount } = renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership: restrictedTo(...can) });
    expect(
      await screen.findByText(/^Se digitou errado, peça a quem pode estornar a compra e registrar de novo: /),
    ).toBeInTheDocument();
    unmount();

    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership: restrictedTo(...can, "freight:create") });
    expect(await screen.findByText(/^Se digitou errado, estorne a compra: /)).toBeInTheDocument();
  });

  it("shows the not-found state", async () => {
    server.use(
      http.get("/input-purchases/{id}", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    serveMovements(() => []);
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    expect(await screen.findByRole("link", { name: "Voltar para compras de insumos" })).toBeInTheDocument();
  });

  it("shows the forbidden state without input_purchase:read", () => {
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />, { membership: restrictedTo("title:read") });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("refreshes the purchase while it waits", async () => {
    serveNoInvoices();
    let reads = 0;
    serveInputPurchase(() => {
      reads += 1;
      return anInputPurchase();
    });
    serveMovements(() => []);
    renderPage(<InputPurchasePage id={INPUT_PURCHASE_ID} />);
    await screen.findByText(/Aguardando o estoque/);
    await waitFor(() => expect(reads).toBeGreaterThan(1), { timeout: 8_000 });
  });
});
