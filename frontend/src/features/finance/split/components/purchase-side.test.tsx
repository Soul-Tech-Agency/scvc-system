import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { todayInBrasilia } from "@/lib/period";
import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import { PurchasePage } from "../../components/purchase-page";
import { PurchasesPage } from "../../components/purchases-page";
import { BOARD_PRICE_ID, PURCHASE_ID, PRODUCER_ID, SOY_ID, TICKET_ID, aBoardPrice } from "../../test/factories";
import { renderPage, serveBoardPrices, serveContract, serveNoInvoices, servePurchase, servePurchases } from "../../test/helpers";
import { aNote, aSplitPurchase, sc } from "../test/factories";
import { FUNRURAL_ID, aProducerTax, producerWithholdings, serveProducerWithholdings } from "../../test/withholdings";
import { serveFixPurchase, serveLinkPurchase, servePurchaseTickets } from "../test/serve";
import { PurchaseFixationDialog } from "./purchase-fixation-dialog";
import { LinkTicketDialog, ticketOptionText } from "./purchase-ticket-dialogs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

const toFix = aSplitPurchase({
  status: "pending",
  value: null,
  awaiting_fixation: true,
  contract_number: "004/2026",
  contract_pricing: "to_be_fixed",
  contract_price_per_sack: null,
  contract_premium: 100,
  ticket_id: TICKET_ID,
  ticket_scale_code: "48213",
  quantity: sc(300),
  purchased_on: "2026-03-10",
  title_id: null,
  items: [{ quantity: sc(300), price_per_sack: null, value: null, board_price: null, board_price_effective_at: null, board_price_id: null }],
});

function serveTodayBoardPrice() {
  return serveBoardPrices(() => [aBoardPrice({ price_per_sack: 12_500, effective_at: `${todayInBrasilia()}T11:00:00Z` })]);
}

describe("Registrar fixação of a part a fixar (#130 AC-3a)", () => {
  beforeEach(() => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
  });

  it("prices the whole part at the lousa plus the contract's adicional", async () => {
    serveTodayBoardPrice();
    serveContract(() => null);
    const fix = serveFixPurchase(() => aSplitPurchase());
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />, {
      membership: restrictedTo("purchase:update", "board_price:read"),
    });

    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    expect(plain(dialog)).toContain("Compra de Soja · Produtor A · 300,00 sc · ticket 48213");
    expect(plain(dialog)).toContain("Esta fixação vale para a parte inteira: 300,00 sc (18.000 kg).");
    expect(plain(dialog)).toContain("Adicional do contrato: R$ 1,00 / sc");
    expect(within(dialog).queryByRole("textbox", { name: /Preço combinado/ })).not.toBeInTheDocument();
    expect(await within(dialog).findByText(/Preço R\$\s126,00 \/ sc · Valor R\$\s37\.800,00/)).toBeVisible();
    expect(within(dialog).getByText(/Preço por saca: R\$\s126,00 \(lousa mais adicional do contrato\)/)).toBeVisible();
    expect(within(dialog).getByText("Para fixar por outro preço, peça a quem pode negociar preço.")).toBeVisible();
    expect(within(dialog).getByText(/Os impostos do produtor serão retidos como o cadastro dele manda/)).toBeVisible();
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(fix.bodies).toHaveLength(1));
    expect(fix.bodies[0]).toEqual({ fixed_on: todayInBrasilia(), board_price_id: BOARD_PRICE_ID });
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Fixação registrada."));
  });

  it("takes the agreed price with price:negotiate and refuses a part no longer waiting", async () => {
    serveTodayBoardPrice();
    serveContract(() => null);
    const fix = serveFixPurchase(() => ({
      status: 422,
      code: "purchase_not_awaiting_fixation",
      message: "Esta compra não está esperando fixação.",
    }));
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />, {
      membership: restrictedTo("purchase:update", "price:negotiate", "board_price:read"),
    });
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    const agreed = within(dialog).getByRole("textbox", { name: /Preço combinado/ });
    await waitFor(() => expect(agreed).toHaveValue("126,00"));
    await userEvent.clear(agreed);
    await userEvent.type(agreed, "13000");
    expect(await within(dialog).findByText(/Preço R\$\s130,00 \/ sc/)).toBeVisible();
    expect(within(dialog).getByText(/R\$\s4,00 acima da lousa/)).toBeVisible();
    expect(within(dialog).getByText(/Lousa R\$\s125,00 \+ adicional R\$\s1,00 = R\$\s126,00/)).toBeVisible();
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Observação do preço/ }), "Combinado por telefone");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(fix.bodies).toHaveLength(1));
    expect(fix.bodies[0]).toMatchObject({ price_per_sack: 13_000, price_note: "Combinado por telefone" });
    expect(await within(dialog).findByText("Esta compra não está esperando fixação.")).toBeVisible();
    expect(within(dialog).getByRole("button", { name: "Registrar fixação" })).toBeDisabled();
  });

  it("restores the lousa price and drops the note when the price goes back to the reference", async () => {
    serveTodayBoardPrice();
    serveContract(() => null);
    const fix = serveFixPurchase(() => aSplitPurchase());
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />, {
      membership: restrictedTo("purchase:update", "price:negotiate", "board_price:read"),
    });
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    const agreed = within(dialog).getByRole("textbox", { name: /Preço combinado/ });
    await waitFor(() => expect(agreed).toHaveValue("126,00"));
    await userEvent.clear(agreed);
    await userEvent.type(agreed, "12250");
    expect(await within(dialog).findByText(/R\$\s3,50 abaixo da lousa/)).toBeVisible();
    await userEvent.click(within(dialog).getByRole("button", { name: "Usar o preço da lousa" }));
    expect(within(dialog).queryByRole("textbox", { name: /Observação do preço/ })).not.toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(fix.bodies).toHaveLength(1));
    expect(fix.bodies[0]).toEqual({ fixed_on: todayInBrasilia(), board_price_id: BOARD_PRICE_ID });
  });

  it("goes back to the lousa price, read-only, when a typed price is forbidden", async () => {
    serveTodayBoardPrice();
    serveContract(() => null);
    serveFixPurchase(() => ({ status: 403, code: "forbidden", message: "Sem permissão." }));
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />, {
      membership: restrictedTo("purchase:update", "price:negotiate", "board_price:read"),
    });
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    const agreed = within(dialog).getByRole("textbox", { name: /Preço combinado/ });
    await waitFor(() => expect(agreed).toHaveValue("126,00"));
    await userEvent.clear(agreed);
    await userEvent.type(agreed, "13000");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    expect(
      await within(dialog).findByText("Você não tem permissão para negociar o preço. Use o preço da lousa ou peça a quem pode."),
    ).toBeVisible();
    expect(within(dialog).queryByRole("textbox", { name: /Preço combinado/ })).not.toBeInTheDocument();
    expect(within(dialog).getByText(/Preço por saca: R\$\s126,00/)).toBeVisible();
  });

  it("counts the price note against 500 and has no serious axe violation, with and without price:negotiate", async () => {
    serveTodayBoardPrice();
    serveContract(() => null);
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />, {
      membership: restrictedTo("purchase:update", "price:negotiate", "board_price:read"),
    });
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    const agreed = within(dialog).getByRole("textbox", { name: /Preço combinado/ });
    await waitFor(() => expect(agreed).toHaveValue("126,00"));
    await userEvent.clear(agreed);
    await userEvent.type(agreed, "13000");
    await userEvent.type(within(dialog).getByRole("textbox", { name: /Observação do preço/ }), "Combinado");
    expect(within(dialog).getByText("9/500")).toBeVisible();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation on the read-only fixação dialog", async () => {
    serveTodayBoardPrice();
    serveContract(() => null);
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />, {
      membership: restrictedTo("purchase:update", "board_price:read"),
    });
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    await within(dialog).findByText(/Preço R\$\s126,00 \/ sc/);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("withholds the producer's taxes, shows the net payable and splits it in installments", async () => {
    serveTodayBoardPrice();
    serveContract(() => null);
    serveProducerWithholdings(() => producerWithholdings([aProducerTax()]));
    const fix = serveFixPurchase(() => aSplitPurchase());
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />, {
      membership: restrictedTo("purchase:update", "board_price:read", "withholding_tax:read"),
    });
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    expect(await within(dialog).findByText(/Impostos retidos R\$\s616,14 · A pagar a Produtor A R\$\s37\.183,86/)).toBeVisible();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Parcelar" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(fix.bodies).toHaveLength(1));
    expect(fix.bodies[0]).toMatchObject({
      withholding_tax_ids: [FUNRURAL_ID],
      installments: [{ due_on: todayInBrasilia(), amount: 3_718_386 }],
    });
  });

  it("puts a refused price note on its field, not in the blocking alert", async () => {
    serveTodayBoardPrice();
    serveContract(() => null);
    serveFixPurchase(() => ({ status: 422, code: "invalid", message: "A observação passa de 500 caracteres.", field: "price_note" }));
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />, {
      membership: restrictedTo("purchase:update", "price:negotiate", "board_price:read"),
    });
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    const agreed = within(dialog).getByRole("textbox", { name: /Preço combinado/ });
    await waitFor(() => expect(agreed).toHaveValue("126,00"));
    await userEvent.clear(agreed);
    await userEvent.type(agreed, "13000");
    const note = within(dialog).getByRole("textbox", { name: /Observação do preço/ });
    await userEvent.type(note, "Combinado");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    await waitFor(() => expect(note).toHaveAccessibleDescription(/A observação passa de 500 caracteres\./));
    expect(note).toHaveAttribute("aria-invalid", "true");
    expect(dialog.querySelector('[data-slot="alert"]')).toBeNull();
  });

  it.each([
    { field: "withholding_tax_ids", message: "Imposto não encontrado." },
    { field: "installments", message: "A soma das parcelas precisa ser igual ao valor líquido." },
  ])("puts a refused $field on its field, not in the blocking alert", async ({ field, message }) => {
    serveTodayBoardPrice();
    serveContract(() => null);
    serveProducerWithholdings(() => producerWithholdings([aProducerTax()]));
    serveFixPurchase(() => ({ status: 422, code: "invalid", message, field }));
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />, {
      membership: restrictedTo("purchase:update", "board_price:read", "withholding_tax:read"),
    });
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    expect(await within(dialog).findByText(/Impostos retidos R\$\s616,14/)).toBeVisible();
    await userEvent.click(within(dialog).getByRole("radio", { name: "Parcelar" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    expect(await within(dialog).findByText(message)).toBeVisible();
    expect(dialog.querySelector('[data-slot="alert"]')).toBeNull();
  });

  it("refuses a date before the purchase", async () => {
    serveTodayBoardPrice();
    serveContract(() => null);
    renderPage(<PurchaseFixationDialog open onOpenChange={() => undefined} purchase={toFix} />);
    const dialog = await screen.findByRole("dialog", { name: "Registrar fixação" });
    const date = within(dialog).getByRole("textbox", { name: "Data da fixação" });
    await userEvent.clear(date);
    await userEvent.type(date, "01/03/2026");
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar fixação" }));
    expect(await within(dialog).findByText("A fixação não pode ser antes da compra (10/03/2026).")).toBeVisible();
  });
});

describe("Ligar a um ticket (#130 AC-8)", () => {
  it("dates each ticket by its second weighing in Brasília", () => {
    const option = { ticket_id: TICKET_ID, scale_code: "48213", second_weighing_at: "2026-03-11T01:30:00Z", final_weight: sc(400), purchased_quantity: 0, free_quantity: sc(400), harvest_id: null };
    expect(ticketOptionText(option).replace(/\u00a0/g, " ")).toBe("Ticket 48213 · 10/03/2026 · livre 400,00 sc");
  });

  it("lists the producer's tickets with free weight and links the purchase", async () => {
    vi.spyOn(notify, "success").mockImplementation(() => "");
    const tickets = servePurchaseTickets([
      { ticket_id: TICKET_ID, scale_code: "48213", second_weighing_at: "2026-03-10T14:00:00-03:00", final_weight: sc(400), purchased_quantity: 0, free_quantity: sc(400), harvest_id: null },
      { ticket_id: "t2", scale_code: "48100", second_weighing_at: "2026-03-09T14:00:00-03:00", final_weight: sc(100), purchased_quantity: sc(50), free_quantity: sc(50), harvest_id: null },
    ]);
    const link = serveLinkPurchase(() => aSplitPurchase({ ticket_id: TICKET_ID }));
    const purchase = aSplitPurchase({ quantity: sc(100) });
    renderPage(<LinkTicketDialog open onOpenChange={() => undefined} purchase={purchase} />);

    const dialog = await screen.findByRole("dialog", { name: "Ligar a compra a um ticket" });
    await waitFor(() => expect(tickets.queries[0]?.get("producer_id")).toBe(PRODUCER_ID));
    expect(tickets.queries[0]?.get("product_id")).toBe(SOY_ID);
    expect(await within(dialog).findByText("Depois de ligar: 300,00 sc livres no ticket.")).toBeVisible();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Ticket" }));
    expect(await screen.findByRole("option", { name: /48100.*Peso livre menor que a compra\./ })).toHaveAttribute("aria-disabled", "true");
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(dialog).getByRole("button", { name: "Ligar ao ticket" }));
    await waitFor(() => expect(link.bodies).toEqual([{ ticket_id: TICKET_ID }]));
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Compra ligada ao ticket 48213."));
  });
});

describe("A purchase of a split (#130 AC-3a, AC-7, AC-9a, AC-10)", () => {
  it("shows a part a fixar with its ticket, the scale alert and its note, and unlinks it", async () => {
    serveNoInvoices();
    serveBoardPrices(() => []);
    serveContract(() => null);
    servePurchase(() => ({ ...toFix, ticket_alert: "ticket_reverted", note: aNote({ number: "5531" }) }) as never);
    const link = serveLinkPurchase(() => aSplitPurchase());
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByRole("heading", { name: /A fixar/ })).toBeVisible();
    expect(screen.getByText(/Esta parte entrou a fixar no contrato 004\/2026/)).toBeVisible();
    expect(screen.getAllByText("Ticket estornado na balança: confira as compras deste ticket.").length).toBeGreaterThan(0);
    expect(screen.getByText("NF 5531 · por sacas")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Definir preço" })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Mais ações" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Desligar do ticket" }));
    const confirm = await screen.findByRole("alertdialog", { name: "Desligar a compra do ticket 48213?" });
    await userEvent.click(within(confirm).getByRole("button", { name: "Desligar" }));
    await waitFor(() => expect(link.bodies).toEqual([{ ticket_id: null }]));
  });

  it("lists the purchases with ticket, note and the A fixar filter and strip", async () => {
    const record = servePurchases((query) =>
      query.get("awaiting_fixation") === "true" && query.get("per_page") === "1"
        ? [toFix]
        : query.get("per_page") === "1"
          ? []
          : [toFix, aSplitPurchase({ id: "p2", note: aNote({ number: "77", basis: "ticket" }) })],
    );
    renderPage(<PurchasesPage />);
    expect(await screen.findByText("1 parte está esperando a fixação do produtor.")).toBeVisible();
    expect(record.queries.some((query) => query.get("status") === "pending" && query.get("awaiting_fixation") === "false")).toBe(true);
    const table = await screen.findByRole("table", { name: /compras/i });
    expect(plain(table)).toContain("Ticket 48213");
    expect(plain(table)).toContain("Sem ticket");
    expect(plain(table)).toContain("NF 77 · por ticket");
    expect(plain(table)).toContain("A fixar");
    await userEvent.click(screen.getByRole("button", { name: "Ver partes" }));
    await waitFor(() =>
      expect(record.queries.some((query) => query.get("awaiting_fixation") === "true" && query.get("per_page") !== "1")).toBe(true),
    );
  });
});

