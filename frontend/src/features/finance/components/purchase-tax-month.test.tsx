import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aMonthSummary } from "../period-close/test/factories";
import { aGuide, aPlan, anItem } from "../period-close/test/recompute";
import { apiError, closeHttp, failWith, serveMonths, serveRecompute } from "../period-close/test/serve";
import { PURCHASE_ID, TITLE_ID, aPurchase } from "../test/factories";
import { renderPage, serveNoInvoices, servePurchase } from "../test/helpers";
import { aPurchaseWithholding } from "../test/withholdings";
import { PurchasePage } from "./purchase-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const RECOMPUTE = "/purchase-withholdings/recompute-competence";

const held = aPurchase({
  producer_name: "João",
  purchased_on: "2026-11-28",
  value: 1_000_000,
  gross_value: 1_000_000,
  withheld_value: 16_300,
  net_value: 983_700,
  withholdings: [aPurchaseWithholding({ amount: 16_300 })],
  stock_movement_id: "01960000-0000-7000-8000-0000000004c1",
  title_id: TITLE_ID,
  title_description: "Compra de Soja em 28/11/2026",
  title_amount: 983_700,
  title_status: "open",
  title_overdue: false,
  title_next_due_on: "2026-12-28",
  title_installments_count: 1,
  title_has_settlements: false,
  competence_pending: "2026-12-01",
  competence_pending_reason: "held_leaving_settled",
});

const moved = { ...held, competence: "2026-12-01", competence_pending: null, competence_pending_reason: null };

const move = aPlan(
  "this-purchase",
  [anItem(PURCHASE_ID, "2026-11-01", "2026-12-01", 16_300)],
  [aGuide("2026-11-01", 48_900, 32_600), aGuide("2026-12-01", 32_600, 48_900)],
);

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/\u00a0/g, " ");
}

function rowsOf(name: string): string[] {
  return within(screen.getByRole("table", { name }))
    .getAllByRole("row")
    .slice(1)
    .map(plain);
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("the month of a purchase's tax, corrected from the purchase (#172)", () => {
  it("simulates only this purchase and applies exactly what was shown (AC-3)", async () => {
    const bodies = serveRecompute(() => move);
    servePurchase(() => (bodies.some((body) => body.mode === "apply") ? moved : held));
    serveNoInvoices();
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    await user.click(await screen.findByRole("button", { name: "Simular a mudança" }));
    await screen.findByRole("table", { name: "Guias que mudam" });
    const changed = rowsOf("Guias que mudam");
    expect(changed[0]).toMatch(/^Funrural de 11\/2026R\$ 489,00R\$ 326,00.*163,00$/);
    expect(changed[1]).toBe("Funrural de 12/2026R$ 326,00R$ 489,00R$ 163,00");
    expect(bodies).toEqual([{ mode: "dry_run", purchase_ids: [PURCHASE_ID] }]);
    expect(await seriousAxeViolations()).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Aplicar a mudança" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aplicar a mudança do mês?" });
    expect(plain(dialog)).toContain(
      "2 guias mudam de valor, como mostrado na página. De outros meses abertos, também mudam: Funrural de 12/2026, de R$ 326,00 para R$ 489,00. Guias já pagas, mesmo em parte, não são alteradas.",
    );
    expect(bodies).toHaveLength(1);
    await user.click(within(dialog).getByRole("button", { name: "Aplicar a mudança" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Mês do imposto corrigido."));
    expect(bodies[1]).toEqual({ mode: "apply", purchase_ids: [PURCHASE_ID], plan_digest: "this-purchase" });
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Impostos retidos" })).toHaveFocus());
    expect(screen.getByRole("link", { name: "Ver os impostos retidos de 12/2026" })).toBeInTheDocument();
    expect(screen.queryByText("Mantida no mês já pago")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Simular a mudança" })).not.toBeInTheDocument();
    expect(screen.queryByRole("table", { name: "Guias que mudam" })).not.toBeInTheDocument();
  });

  it("keeps a guide already paid, even one cent, and offers nothing to apply (AC-4)", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    serveRecompute(() =>
      aPlan(
        "paid",
        [anItem(PURCHASE_ID, "2026-11-01", "2026-12-01", 16_300, "held_leaving_settled")],
        [aGuide("2026-11-01", 48_900, 48_900, 1, -16_300), aGuide("2026-12-01", 32_600, 32_600, 0, 16_300)],
      ),
    );
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Simular a mudança" }));

    await screen.findByRole("table", { name: "Guias que não serão alteradas" });
    const kept = rowsOf("Guias que não serão alteradas");
    expect(kept[0]).toMatch(/^Funrural de 11\/2026R\$ 489,00R\$ 326,00.*Guia já paga \(R\$ 0,01\)\. Não é alterada\.$/);
    expect(kept[1]).toContain("mexeria em uma guia já paga");
    expect(screen.queryByRole("table", { name: "Guias que mudam" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aplicar a mudança" })).not.toBeInTheDocument();
  });

  it("says so when no guide changes, and still corrects the month written in the purchase", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    let plan = aPlan("nothing", [], []);
    serveRecompute(() => plan);
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Simular a mudança" }));
    expect(await screen.findByText("Nenhuma guia muda. Não há o que corrigir nesta compra.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aplicar a mudança" })).not.toBeInTheDocument();

    plan = aPlan("month", [anItem(PURCHASE_ID, "2026-11-01", "2026-12-01", 0, "competence_only")], []);
    await userEvent.click(screen.getByRole("button", { name: "Simular a mudança" }));
    expect(
      await screen.findByText("Nenhuma guia muda de valor. Só o mês registrado na compra é acertado."),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Aplicar a mudança" })).toBeInTheDocument();
  });

  it("changes nothing when something was saved after the simulation (AC-7)", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    serveRecompute(() => move);
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await user.click(await screen.findByRole("button", { name: "Simular a mudança" }));
    await user.click(await screen.findByRole("button", { name: "Aplicar a mudança" }));
    const message = "Os dados mudaram desde a simulação. Simule de novo antes de aplicar.";
    server.use(
      closeHttp.post(RECOMPUTE, ({ response }) => response(409).json(apiError("recompute_plan_changed", message))),
    );
    const dialog = await screen.findByRole("alertdialog", { name: "Aplicar a mudança do mês?" });
    await user.click(within(dialog).getByRole("button", { name: "Aplicar a mudança" }));

    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Aplicar a mudança" })).toHaveFocus());
    expect(screen.getByText("Mantida no mês já pago")).toBeInTheDocument();
  });

  it("reads the purchase again after a lost answer, so a change already saved leaves nothing to apply", async () => {
    let saved = false;
    servePurchase(() => (saved ? moved : held));
    serveNoInvoices();
    serveRecompute(() => move);
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await user.click(await screen.findByRole("button", { name: "Simular a mudança" }));
    await user.click(await screen.findByRole("button", { name: "Aplicar a mudança" }));
    server.use(
      closeHttp.post(RECOMPUTE, ({ response }) => {
        saved = true;
        return response.untyped(HttpResponse.error());
      }),
    );
    const dialog = await screen.findByRole("alertdialog", { name: "Aplicar a mudança do mês?" });
    await user.click(within(dialog).getByRole("button", { name: "Aplicar a mudança" }));

    expect(
      await within(dialog).findByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText("Mantida no mês já pago")).not.toBeInTheDocument());
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Impostos retidos" })).toHaveFocus());
    expect(screen.queryByRole("table", { name: "Guias que mudam" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aplicar a mudança" })).not.toBeInTheDocument();
  });

  it("shows the API's message when the simulation fails, and tries again", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    failWith("post", RECOMPUTE, 500, apiError("internal", "Algo deu errado. Tente de novo."));
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Simular a mudança" }));
    expect(await screen.findByText("Algo deu errado. Tente de novo.")).toBeInTheDocument();

    serveRecompute(() => move);
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("table", { name: "Guias que mudam" })).toBeInTheDocument();
  });

  it("tells who isn't the owner why, and who can correct it, with no button (AC-8)", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read") });

    expect(await screen.findByText("Mantida no mês já pago")).toBeInTheDocument();
    expect(screen.getByText("Só o dono pode corrigir o mês do imposto.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Simular a mudança" })).not.toBeInTheDocument();
  });

  it.each([
    ["closed", "Mês fechado", /está fechado\. O dono precisa reabrir o mês e simular a mudança\.$/],
    ["reopened", "Passa para 12/2026", /^Pela nota, o mês é 12\/2026\. Falta o dono confirmar a mudança\.$/],
  ])("reads the month's state now: %s", async (state, mark, sentence) => {
    servePurchase(() => ({ ...held, competence_pending_reason: "held_period_closed" }));
    serveNoInvoices();
    serveMonths(() => [aMonthSummary({ month: "2026-12" }), aMonthSummary({ month: "2026-11", state })]);
    renderPage(<PurchasePage id={PURCHASE_ID} />);

    expect(await screen.findByText(mark)).toBeInTheDocument();
    expect(screen.getByText(sentence)).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Simular a mudança" })).toBeInTheDocument();
  });

  it("doesn't say that the month is closed to who can't read its state", async () => {
    servePurchase(() => ({ ...held, competence_pending_reason: "held_period_closed" }));
    serveNoInvoices();
    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read") });

    expect(await screen.findByText("Não mudou de mês")).toBeInTheDocument();
    expect(
      screen.getByText(/estava fechado\. Com os dois abertos, o dono simula a mudança\.$/),
    ).toBeInTheDocument();
    expect(screen.queryByText("Mês fechado")).not.toBeInTheDocument();
  });

  it("asks to reopen a closed month when the simulation keeps the guides because of it", async () => {
    servePurchase(() => ({ ...held, competence_pending_reason: "held_installments" }));
    serveNoInvoices();
    serveRecompute(() =>
      aPlan(
        "closed",
        [anItem(PURCHASE_ID, "2026-11-01", "2026-12-01", 16_300, "held_period_closed")],
        [aGuide("2026-11-01", 48_900, 48_900, 0, -16_300), aGuide("2026-12-01", 32_600, 32_600, 0, 16_300)],
      ),
    );
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Simular a mudança" }));

    expect(await screen.findAllByText("Há um mês fechado nesta mudança. Reabra-o e simule de novo.")).toHaveLength(2);
  });
});
