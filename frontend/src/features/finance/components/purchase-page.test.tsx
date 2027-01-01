import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { CONTRACT_NOTICES_KEY } from "@/lib/records/contract-notices";
import { aMovement, errorBody } from "@/test/factories";
import { setViewportWidth } from "@/test/match-media";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import {
  BOARD_PRICE_ID,
  CONTRACT_ID,
  PRODUCER_ID,
  PURCHASE_ID,
  TITLE_ID,
  aBoardPrice,
  aPurchase,
  aPurchaseAboveContract,
  sacks,
} from "../test/factories";
import { renderPage, serveBoardPrices, serveNoInvoices, servePurchase } from "../test/helpers";
import { PurchasePage } from "./purchase-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const MOVEMENT = "01960000-0000-7000-8000-0000000004a1";

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

const fixation = aPurchase({
  producer_name: "Ana",
  contract_partner_name: "Ana",
  contract_pricing: "to_be_fixed",
  contract_price_per_sack: null,
  contract_premium: 100,
  stock_movement_id: MOVEMENT,
  value: 2_420_000,
  items: [
    {
      quantity: sacks(200),
      price_per_sack: 12_100,
      value: 2_420_000,
      board_price: 12_000,
      board_price_effective_at: "2026-03-10T11:00:00Z",
      board_price_id: BOARD_PRICE_ID,
    },
  ],
  title_id: TITLE_ID,
  title_description: "Compra de Soja em 10/03/2026",
  title_amount: 2_420_000,
  title_status: "open",
  title_overdue: false,
  title_next_due_on: "2026-03-10",
  title_installments_count: 1,
  title_has_settlements: false,
});

const pending = aPurchase({
  status: "pending",
  producer_name: "Magno",
  contract_id: null,
  contract_kind: null,
  contract_partner_name: null,
  contract_pricing: null,
  contract_price_per_sack: null,
  contract_quantity: null,
  contract_payment_modality: null,
  quantity: sacks(100),
  purchased_on: "2026-03-08",
  value: null,
  items: [
    {
      quantity: sacks(100),
      price_per_sack: null,
      value: null,
      board_price: null,
      board_price_effective_at: null,
      board_price_id: null,
    },
  ],
});

afterEach(() => {
  vi.useRealTimers();
});

describe("PurchasePage", () => {
  it("shows a purchase priced by a contract a fixar with its lousa, conta, and movement", async () => {
    serveNoInvoices();
    servePurchase(() => fixation);
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Compra de Soja" })).toBeInTheDocument();
    expect(screen.getByText("Ana · 12/03/2026")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Situação: Precificada" })).toBeInTheDocument();
    expect(plain(screen.getByText(/^A compra está registrada/))).toBe("A compra está registrada: R$ 24.200,00 a pagar a Ana.");
    expect(screen.queryByText(/Aguardando o estoque/)).not.toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Ver a conta a pagar" })[0]).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    const values = screen.getByRole("table", { name: "Valores da compra" });
    expect(plain(within(values).getByText(/^Lousa de/))).toBe(
      "Lousa de R$ 120,00 (desde 08:00 de 10/03/2026) mais adicional do contrato de R$ 1,00",
    );
    expect(screen.getByText(/A lousa muda ao longo do dia/)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: /^Contrato de compra · Ana/ })).toHaveAttribute(
      "href",
      `/comercial/contratos/${CONTRACT_ID}`,
    );
    const bill = screen.getByRole("link", { name: "Compra de Soja em 10/03/2026" }).parentElement;
    expect(bill).toHaveTextContent("vence em");
    expect(bill).not.toHaveTextContent("·");
    expect(screen.getByRole("link", { name: "Ver o movimento" })).toHaveAttribute("href", `/estoque/movimentos/${MOVEMENT}`);
    expect(screen.getByRole("heading", { level: 2, name: "Notas fiscais" })).toBeInTheDocument();
    expect(await screen.findByText("Nenhuma nota anexada a esta compra.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Estornar compra" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Definir preço" })).not.toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).getAllByRole("menuitem").map((item) => item.textContent)).toEqual([
      "Ver o movimento",
      "Ver conta a pagar",
      "Mudar os impostos retidos",
      "Ver histórico",
      "Estornar compra",
    ]);
  });

  it("shows the contract's part, the part above it, and the total of a purchase with two prices", async () => {
    serveNoInvoices();
    servePurchase(() => aPurchaseAboveContract());
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const values = await screen.findByRole("table", { name: "Valores da compra" });
    const rows = within(values).getAllByRole("row").map(plain);
    expect(rows).toHaveLength(4);
    expect(rows[1]).toMatch(/^300,00 sc.*R\$ 110,00 \/ scPreço do contratoR\$ 33\.000,00$/);
    expect(rows[2]).toBe("100,00 scR$ 120,00 / scAcima do contratoR$ 12.000,00");
    expect(rows[3]).toBe("Valor da compraR$ 45.000,00");
    expect(plain(values)).not.toContain("112,50");
  });

  it("keeps the two parts and the total readable on a phone", async () => {
    setViewportWidth(320);
    serveNoInvoices();
    servePurchase(() => aPurchaseAboveContract());
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const values = plain(await screen.findByRole("group", { name: "Valores da compra" }));
    expect(values).toContain("Preço do contratoValorR$ 33.000,00");
    expect(values).toContain("R$ 120,00 / scAcima do contratoValorR$ 12.000,00Valor da compraR$ 45.000,00");
  });

  it("calls the price an average, without what passed the contract, for who can't see contracts", async () => {
    serveNoInvoices();
    servePurchase(() =>
      aPurchaseAboveContract({
        over_contract: { contract_price_per_sack: 11_000, price_per_sack: 12_000, quantity: null, value: null },
      }),
    );
    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read") });
    const values = await screen.findByRole("table", { name: "Valores da compra" });
    const rows = within(values).getAllByRole("row").map(plain);
    expect(rows).toHaveLength(2);
    expect(rows[1]).toMatch(/^400,00 sc.*R\$ 112,50 \/ scPreço médioR\$ 45\.000,00$/);
  });

  it("waits for the stock and defines the price of a purchase without one", async () => {
    serveNoInvoices();
    const success = vi.spyOn(notify, "success");
    let current = pending;
    servePurchase(() => current);
    serveBoardPrices(() => [aBoardPrice({ effective_at: "2026-03-08T11:00:00Z", price_per_sack: 12_000 })]);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/purchases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        current = aPurchase({ ...pending, status: "priced", value: 1_200_000, stock_movement_id: MOVEMENT });
        return response(200).json({ data: current });
      }),
    );
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Sem preço" })).toBeInTheDocument();
    expect(screen.getByText("A compra ainda não tem preço, então não gerou conta a pagar.")).toBeInTheDocument();
    expect(screen.getByText("O preço: pela lousa do dia ou por um contrato.")).toBeInTheDocument();
    expect(
      screen.getByText("Aguardando o estoque: o grão ainda não passou para a companhia. Costuma levar poucos segundos."),
    ).toBeInTheDocument();
    expect(screen.getByText("Ainda não há: ela nasce quando o preço for definido.")).toBeInTheDocument();

    const status = screen.getByRole("heading", { level: 2, name: "Situação: Sem preço" }).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir preço" }));
    const dialog = await screen.findByRole("dialog", { name: "Definir o preço da compra de Soja" });
    expect(dialog).toHaveAccessibleDescription(expect.stringMatching(/Magno · 100,00\ssc · 08\/03\/2026/));
    expect(await within(dialog).findByText(/^Lousa usada: R\$/)).toBeInTheDocument();
    await waitFor(() => expect(plain(within(dialog).getByText(/^Preço:.*00$/))).toBe("Preço: R$ 120,00 / sc · Valor: R$ 12.000,00"));
    expect(await within(dialog).findByText("A conta a pagar vence em 08/03/2026.")).toBeInTheDocument();
    expect(within(dialog).getByText("Para dividir a conta a pagar em parcelas, edite a conta depois.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir preço" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Preço definido."));
    expect(bodies).toEqual([{ spot_price: { board_price_id: BOARD_PRICE_ID, premium: 0 }, due_on: "2026-03-08" }]);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Precificada" })).toHaveFocus();
  });

  const dayPrices = [
    aBoardPrice({ id: "bp3", effective_at: "2026-03-08T17:00:00Z", price_per_sack: 12_150 }),
    aBoardPrice({ id: "bp2", effective_at: "2026-03-08T11:00:00Z", price_per_sack: 12_000 }),
  ];

  async function openPriceDialog() {
    const status = (await screen.findByRole("heading", { level: 2, name: "Situação: Sem preço" })).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir preço" }));
    return screen.findByRole("dialog");
  }

  it("shows the moment of the purchase and defines its price by the lousa of that hour (AC-16, AC-17)", async () => {
    serveNoInvoices();
    servePurchase(() => aPurchase({ ...pending, purchased_at: "2026-03-08T14:00:00Z" }));
    serveBoardPrices(() => dayPrices);
    const bodies: unknown[] = [];
    server.use(
      http.patch("/purchases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aPurchase({ ...pending, status: "priced" }) });
      }),
    );
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText("Magno · 08/03/2026 às 11:00")).toBeInTheDocument();
    expect(screen.getByText("08/03/2026 às 11:00")).toBeInTheDocument();

    const dialog = await openPriceDialog();
    expect(dialog).toHaveAccessibleDescription(expect.stringMatching(/Magno · 100,00\ssc · 08\/03\/2026 às 11:00/));
    expect(plain(await within(dialog).findByText(/^Lousa usada: R\$/))).toBe(
      "Lousa usada: R$ 121,50 · desde 14:00 de 08/03/2026",
    );
    expect(within(dialog).queryByRole("combobox", { name: "Lousa usada" })).not.toBeInTheDocument();
    await within(dialog).findByText("A conta a pagar vence em 08/03/2026.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir preço" }));
    await waitFor(() =>
      expect(bodies).toEqual([{ spot_price: { board_price_id: "bp3", premium: 0 }, due_on: "2026-03-08" }]),
    );
  });

  it("keeps the dialog open with the reason when the purchase was priced meanwhile", async () => {
    serveNoInvoices();
    servePurchase(() => pending);
    serveBoardPrices(() => [aBoardPrice({ effective_at: "2026-03-08T11:00:00Z" })]);
    server.use(
      http.patch("/purchases/{id}", ({ response }) =>
        response(422).json(errorBody("purchase_not_pending", "Esta compra já tem preço ou foi cancelada.")),
      ),
    );
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const status = (await screen.findByRole("heading", { level: 2, name: "Situação: Sem preço" })).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir preço" }));
    const dialog = await screen.findByRole("dialog");
    await within(dialog).findByText(/^Lousa usada: R\$/);
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir preço" }));
    expect(await within(dialog).findByText("Esta compra já tem preço ou foi cancelada.")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
  });

  it("asks before pricing above the contract and sends the confirmation", async () => {
    serveNoInvoices();
    servePurchase(() => pending);
    serveBoardPrices(() => [aBoardPrice({ effective_at: "2026-03-08T11:00:00Z" })]);
    const bodies: unknown[] = [];
    const question = "Esta compra passa a quantidade do contrato 004/2026 em 60 kg (1,00 sc). Confirme para lançar assim.";
    server.use(
      http.patch("/purchases/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return bodies.length === 1
          ? response(422).json(errorBody("allocation_over_contract", question))
          : response(200).json({ data: aPurchase({ ...pending, status: "priced" }) });
      }),
    );
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const dialog = await openPriceDialog();
    await within(dialog).findByText(/^Lousa usada: R\$/);
    await userEvent.click(within(dialog).getByRole("button", { name: "Definir preço" }));

    const confirm = await screen.findByRole("alertdialog", { name: "Lançar acima do contrato?" });
    await userEvent.click(within(confirm).getByRole("button", { name: "Lançar assim mesmo" }));

    await waitFor(() => expect(bodies).toHaveLength(2));
    expect(bodies[1]).toMatchObject({ confirm_over_contract: true });
  });

  it("keeps contracts out of the price of a purchase without safra", async () => {
    serveNoInvoices();
    servePurchase(() => aPurchase({ ...pending, harvest_id: null, harvest_name: null }));
    serveBoardPrices(() => [aBoardPrice({ effective_at: "2026-03-08T11:00:00Z" })]);
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const status = (await screen.findByRole("heading", { level: 2, name: "Situação: Sem preço" })).closest("[role='status']");
    await userEvent.click(within(status as HTMLElement).getByRole("button", { name: "Definir preço" }));
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByRole("radio", { name: "Por um contrato" })).toBeDisabled();
    expect(within(dialog).getByText("Contratos são de uma safra, e esta compra não tem safra.")).toBeInTheDocument();
    expect(within(dialog).queryByText("Contratos são de uma safra. Escolha a safra da compra.")).not.toBeInTheDocument();
  });

  it("explains a purchase the stock refused, canceled, undid, or kept as Desfeita", async () => {
    serveNoInvoices();
    let current = aPurchase({ ...pending, status: "canceled", rejection_code: "insufficient_stock" });
    servePurchase(() => current);
    const first = renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Cancelada" })).toBeInTheDocument();
    expect(
      screen.getByText("O estoque recusou esta compra. O produtor não tinha mais essa quantidade no estoque."),
    ).toBeInTheDocument();
    expect(screen.getAllByRole("link", { name: "Registrar compra" })[0]).toHaveAttribute(
      "href",
      expect.stringContaining(`/comercial/compras/nova?produtor=${PRODUCER_ID}`),
    );
    expect(screen.getByText("Nada a pagar: a compra foi cancelada.")).toBeInTheDocument();
    first.unmount();

    current = aPurchase({ ...pending, status: "canceled", rejection_code: "stock_closed" });
    const second = renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText("O estoque recusou esta compra. O estoque recusou a compra.")).toBeInTheDocument();
    expect(screen.getByText("Código: stock_closed")).toBeInTheDocument();
    second.unmount();

    current = aPurchase({ ...fixation, status: "canceled", title_status: "reversed", title_next_due_on: null });
    const third = renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(
      await screen.findByText(
        "O estoque desfez o movimento desta compra. A conta a pagar foi estornada e o grão voltou ao saldo do produtor.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("Nada a corrigir: esta compra não vale. Registre outra, se for o caso.")).toBeInTheDocument();
    const money = screen.getByRole("region", { name: "No financeiro e no estoque" });
    expect(within(money).getByRole("link", { name: "Compra de Soja em 10/03/2026" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    expect(within(money).getByText("Estornada")).toBeInTheDocument();
    third.unmount();

    current = aPurchase({ ...fixation, status: "reverted", title_has_settlements: true });
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Desfeita" })).toBeInTheDocument();
    expect(screen.getByText("Estorne as baixas da conta a pagar.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar compra" })).not.toBeInTheDocument();
  });

  it("sends who can't reverse a baixa, set the price or undo the purchase to who can", async () => {
    let current = aPurchase({ ...fixation, title_has_settlements: true });
    servePurchase(() => current);
    const membership = restrictedTo("purchase:read");
    const priced = renderPage(<PurchasePage id={PURCHASE_ID} />, { membership });
    expect(
      await screen.findByText(
        "A conta a pagar desta compra tem baixa. Peça a quem pode estornar a baixa antes: com baixa, a compra não é desfeita.",
      ),
    ).toBeInTheDocument();
    priced.unmount();

    current = aPurchase({ ...fixation, status: "reverted", title_has_settlements: true });
    const undone = renderPage(<PurchasePage id={PURCHASE_ID} />, { membership });
    expect(await screen.findByText(/Peça a quem pode estornar as baixas da conta para fechá-la\.$/)).toBeInTheDocument();
    expect(screen.getByText("Peça a quem pode estornar as baixas da conta a pagar.")).toBeInTheDocument();
    undone.unmount();

    current = pending;
    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership });
    expect(
      await screen.findByText(
        "Peça a quem pode definir o preço para gerar a conta a pagar. Se a compra foi registrada por engano, peça a quem pode estornar.",
      ),
    ).toBeInTheDocument();
  });

  it("warns about a baixa before the estorno, reverses the movement, and reads the contracts again once undone", async () => {
    serveNoInvoices();
    const success = vi.spyOn(notify, "success");
    let current = aPurchase({ ...fixation, title_has_settlements: true });
    const reversed: unknown[] = [];
    servePurchase(() => current);
    server.use(
      http.get("/titles/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
      http.post("/movements/{id}/reverse", async ({ params, request, response }) => {
        reversed.push([params.id, await request.json()]);
        current = aPurchase({ ...fixation, status: "canceled" });
        return response(200).json({ negative_balances: [], data: aMovement({ kind: "reversal" }) });
      }),
    );
    const { queryClient } = renderPage(<PurchasePage id={PURCHASE_ID} />);
    queryClient.setQueryData(CONTRACT_NOTICES_KEY, { data: [] });
    expect(
      await screen.findByText(
        "A conta a pagar desta compra tem baixa. Estorne a baixa antes: com baixa, a compra não é desfeita.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Estornar compra" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Estornar a compra de Soja?" });
    expect(await within(dialog).findByText(/A conta a pagar desta compra tem baixa/)).toBeInTheDocument();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Motivo do estorno" }), "Lançada por engano");
    await userEvent.click(within(dialog).getByRole("button", { name: "Estornar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Compra estornada."));
    expect(reversed).toEqual([[MOVEMENT, { reason: "Lançada por engano" }]]);
    expect(await screen.findByRole("heading", { level: 2, name: "Situação: Cancelada" })).toHaveFocus();
    await waitFor(() => expect(queryClient.getQueryState(CONTRACT_NOTICES_KEY)?.isInvalidated).toBe(true));
  });

  it("shows the page states", async () => {
    server.use(
      http.get("/purchases/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    const first = renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para compras" })).toHaveAttribute("href", "/comercial/compras");
    first.unmount();

    server.use(
      http.get("/purchases/{id}", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))),
    );
    const second = renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    second.unmount();

    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("sale:read") });
    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("sends who can't register the purchase again to who can", async () => {
    serveNoInvoices();
    servePurchase(() => fixation);
    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read", "movement:create") });
    expect(
      await screen.findByText(
        /Para mudar o preço ou a quantidade, peça a quem pode estornar e registrar a compra de novo\./,
      ),
    ).toBeInTheDocument();
  });

  it("shows names as text to a member who may not open them", async () => {
    servePurchase(() => fixation);
    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read") });
    expect(await screen.findByRole("heading", { level: 1, name: "Compra de Soja" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ana" })).not.toBeInTheDocument();
    expect(screen.getByText("Compra de Soja em 10/03/2026")).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver o movimento" })).not.toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: "Notas fiscais" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Estornar compra" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Mais ações" })).not.toBeInTheDocument();
  });
});

describe("PurchasePage: waiting for the stock", () => {
  it("announces the refusal as an alert when it happens on the page", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    serveNoInvoices();
    let current = aPurchase({ ...fixation, stock_movement_id: null });
    const reads = servePurchase(() => current);
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText(/^Aguardando o estoque: o grão/)).toBeInTheDocument();
    current = aPurchase({ ...fixation, stock_movement_id: null, status: "canceled", rejection_code: "insufficient_stock" });
    await vi.advanceTimersByTimeAsync(3_000);
    await waitFor(() => expect(reads.queries.length).toBeGreaterThanOrEqual(2));
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByRole("heading", { level: 2, name: "Situação: Cancelada" })).toBeInTheDocument();
  });

  it("says politely that the stock registered the purchase", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    serveNoInvoices();
    let current = aPurchase({ ...fixation, stock_movement_id: null });
    servePurchase(() => current);
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    expect(await screen.findByText(/^Aguardando o estoque: o grão/)).toBeInTheDocument();
    current = fixation;
    await vi.advanceTimersByTimeAsync(3_000);
    expect(await screen.findByText("O estoque registrou a compra.")).toBeInTheDocument();
    expect(screen.queryByText(/^Aguardando o estoque: o grão/)).not.toBeInTheDocument();
  });
});
