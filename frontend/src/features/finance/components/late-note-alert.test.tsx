import { configure, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { restrictedTo } from "@/test/render";

import type { Purchase } from "../api/purchases";
import { PURCHASE_ID, TITLE_ID, aPurchase } from "../test/factories";
import { renderPage, serveNoInvoices, servePurchase } from "../test/helpers";
import { PurchasePage } from "./purchase-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

type LateNote = NonNullable<Purchase["late_note"]>;

const EDIT_PATH = `/comercial/compras/${PURCHASE_ID}/impostos?nota=sim`;

const untaxed = aPurchase({
  producer_name: "Pedro",
  value: 1_000_000,
  gross_value: 1_000_000,
  net_value: 1_000_000,
  producer_note: "without_note",
  stock_movement_id: "01960000-0000-7000-8000-0000000004c1",
  title_id: TITLE_ID,
  title_description: "Compra de Soja em 12/03/2026",
  title_amount: 1_000_000,
  title_status: "open",
  title_overdue: false,
  title_next_due_on: "2026-03-12",
  title_installments_count: 1,
  title_has_settlements: false,
});

function aLateNote(overrides: Partial<LateNote> = {}): LateNote {
  return {
    case: "offer",
    taxes: [{ name: "Funrural", rate: "1.63" }],
    withheld_total: 16_300,
    current_net_value: 1_000_000,
    new_net_value: 983_700,
    closed_month: null,
    ...overrides,
  };
}

const TWO_TAXES = {
  taxes: [
    { name: "Funrural", rate: "1.63" },
    { name: "PIS", rate: "0.2" },
  ],
  withheld_total: 18_300,
  new_net_value: 981_700,
};

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

async function alertOf(title: string): Promise<HTMLElement> {
  const heading = await screen.findByRole("heading", { level: 2, name: title });
  const alert = heading.closest<HTMLElement>('[role="status"]');
  if (!alert) throw new Error("no alert");
  return alert;
}

const offerAlert = () => alertOf("A nota desta compra chegou");

function show(purchase: Purchase, ...permissions: string[]) {
  servePurchase(() => purchase);
  serveNoInvoices();
  return renderPage(<PurchasePage id={PURCHASE_ID} />, {
    ...(permissions.length > 0 ? { membership: restrictedTo("purchase:read", ...permissions) } : {}),
  });
}

describe("the note that arrived after the purchase", () => {
  it("says what the tax would change and offers to withhold it (AC-7)", async () => {
    show({ ...untaxed, late_note: aLateNote() });
    const alert = await offerAlert();
    expect(plain(alert)).toContain(
      "A nota desta compra chegou. Com ela, o Funrural (1,63%) seria de R$ 163,00, e o produtor receberia R$ 9.837,00 em vez de R$ 10.000,00.",
    );
    expect(within(alert).getByRole("link", { name: "Reter o imposto" })).toHaveAttribute("href", EDIT_PATH);
    expect(screen.getByText(/^A compra está registrada:/).compareDocumentPosition(alert)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    expect(alert.compareDocumentPosition(screen.getByRole("heading", { level: 2, name: "A compra" }))).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    expect(await seriousAxeViolations(alert)).toEqual([]);
  });

  it("adds up the taxes of a producer who has more than one", async () => {
    show({ ...untaxed, late_note: aLateNote(TWO_TAXES) });
    const alert = await offerAlert();
    expect(plain(alert)).toContain(
      "Com ela, os impostos (Funrural 1,63%, PIS 0,20%) seriam de R$ 183,00, e o produtor receberia R$ 9.817,00 em vez de R$ 10.000,00.",
    );
    expect(within(alert).getByRole("link", { name: "Reter os impostos" })).toHaveAttribute("href", EDIT_PATH);
  });

  it("waits for the price to say the amount, and still offers the tax (AC-11)", async () => {
    show({
      ...untaxed,
      status: "pending",
      value: null,
      gross_value: null,
      withheld_value: null,
      net_value: null,
      title_id: null,
      late_note: aLateNote({ withheld_total: null, current_net_value: null, new_net_value: null }),
    });
    const alert = await offerAlert();
    expect(within(alert).getByText("A nota desta compra chegou. O valor é calculado quando a compra tiver preço.")).toBeInTheDocument();
    expect(within(alert).getByRole("link", { name: "Reter o imposto" })).toBeInTheDocument();
  });

  it("puts the closed month in the place of the button (AC-11)", async () => {
    show({ ...untaxed, late_note: aLateNote({ closed_month: "2026-11-01" }) });
    const alert = await offerAlert();
    expect(
      within(alert).getByText(
        "O mês 11/2026 está fechado no financeiro. Para fazer esta alteração, o dono precisa reabrir o mês.",
      ),
    ).toBeInTheDocument();
    expect(plain(alert)).toContain("seria de R$ 163,00");
    expect(within(alert).queryByRole("link")).not.toBeInTheDocument();
  });

  it.each([["purchase:update"], ["withholding_tax:read"]])("only informs who has just %s", async (permission) => {
    show({ ...untaxed, late_note: aLateNote() }, permission);
    const alert = await offerAlert();
    expect(plain(alert)).toContain("seria de R$ 163,00");
    expect(within(alert).queryByRole("link")).not.toBeInTheDocument();
  });

  it.each([
    ["one tax", {}, "O Funrural (1,63%) desta compra, R$ 163,00, não foi retido."],
    ["two taxes", TWO_TAXES, "Os impostos (Funrural 1,63%, PIS 0,20%) desta compra, R$ 183,00, não foram retidos."],
  ])("only warns once the producer was paid, with %s (AC-9)", async (_name, taxes, sentence) => {
    show({
      ...untaxed,
      title_has_settlements: true,
      late_note: aLateNote({ ...taxes, case: "paid", closed_month: "2026-11-01" }),
    });
    const alert = await alertOf("A nota chegou depois do pagamento");
    expect(plain(alert)).toBe(
      `A nota chegou depois do pagamento${sentence} O sistema não cobra, não credita e não muda nada sozinho: confira com o contador.`,
    );
    expect(within(alert).queryByRole("link")).not.toBeInTheDocument();
    expect(await seriousAxeViolations(alert)).toEqual([]);
  });

  it("shows nothing when the purchase says nothing about it", async () => {
    show(untaxed);
    expect(await screen.findByText(/^A compra está registrada:/)).toBeInTheDocument();
    expect(screen.queryByText(/^A nota/)).not.toBeInTheDocument();
  });

  it("reads the purchase again on the way back from attaching the note", async () => {
    let purchase: Purchase = untaxed;
    servePurchase(() => purchase);
    serveNoInvoices();
    function Visits() {
      const [away, setAway] = useState(false);
      return (
        <>
          <button type="button" onClick={() => setAway(!away)}>
            Trocar de tela
          </button>
          {away ? null : <PurchasePage id={PURCHASE_ID} />}
        </>
      );
    }
    const { queryClient } = renderPage(<Visits />);
    queryClient.setDefaultOptions({ queries: { retry: false, staleTime: 30_000 } });
    await screen.findByText(/^A compra está registrada:/);

    await userEvent.click(screen.getByRole("button", { name: "Trocar de tela" }));
    purchase = { ...untaxed, late_note: aLateNote() };
    await userEvent.click(screen.getByRole("button", { name: "Trocar de tela" }));
    expect(await offerAlert()).toBeInTheDocument();
  });
});
