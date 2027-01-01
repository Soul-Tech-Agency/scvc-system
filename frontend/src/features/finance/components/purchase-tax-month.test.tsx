import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { afterEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aMonthSummary } from "../period-close/test/factories";
import { aGuide, aPlan, aPlanGuide, anItem, figures } from "../period-close/test/recompute";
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

const FORCE = "Corrigir mesmo com guia paga";
const WITH_REASON = "Simular com o motivo";
const REASON = "A nota do João é de dezembro.";
const NEEDS_REASON =
  "Esta guia já tem pagamento. Sem o motivo do dono, o imposto fica nela. Simule com o motivo para ver se sai.";
const PLAN_CHANGED = "Os dados mudaram desde a simulação. Simule de novo antes de aplicar.";

const keptMonths = (paid: number, amount = 16_300) => [
  aGuide("2026-11-01", 48_900, 48_900, paid, -amount),
  aGuide("2026-12-01", 32_600, 32_600, 0, amount),
];

const heldPlan = {
  ...aPlan("held", [anItem(PURCHASE_ID, "2026-11-01", "2026-12-01", 16_300, "held_leaving_settled")], keptMonths(20_000)),
  guides: [
    aPlanGuide("2026-11-01", figures(48_900, 0, 20_000), undefined, { held: 16_300, notice: NEEDS_REASON }),
    aPlanGuide("2026-12-01", figures(32_600)),
  ],
};

const forcedPlan = {
  ...aPlan("forced", [anItem(PURCHASE_ID, "2026-11-01", "2026-12-01", 16_300, "forced_move")], []),
  guides: [
    aPlanGuide("2026-11-01", figures(48_900, 0, 20_000), figures(48_900, 16_300, 20_000)),
    aPlanGuide("2026-12-01", figures(32_600), figures(48_900)),
  ],
};

async function openReason(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
  await user.click(await screen.findByRole("button", { name: "Simular a mudança" }));
  await user.click(await screen.findByRole("button", { name: FORCE }));
  const field = screen.getByRole("textbox", { name: "Motivo da correção" });
  expect(field).toHaveFocus();
  return field;
}

async function simulateWithReason(user: ReturnType<typeof userEvent.setup>, reason = REASON): Promise<void> {
  await openReason(user);
  await user.paste(reason);
  await user.click(screen.getByRole("button", { name: WITH_REASON }));
  await waitFor(() => expect(screen.getByRole("heading", { level: 3, name: "Simulação com o motivo" })).toHaveFocus());
}

async function openConfirmation(user: ReturnType<typeof userEvent.setup>): Promise<HTMLElement> {
  await user.click(screen.getByRole("button", { name: "Aplicar a mudança" }));
  return screen.findByRole("alertdialog", { name: "Corrigir mesmo com guia paga?" });
}

describe("the month corrected even with a guide already paid (#172, slice 5)", () => {
  it("changes nothing on the page while the server doesn't answer the guides", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    const bodies = serveRecompute(() => ({ ...heldPlan, guides: undefined }));
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Simular a mudança" }));

    await screen.findByRole("table", { name: "Guias que não serão alteradas" });
    expect(rowsOf("Guias que não serão alteradas")[0]).toContain("Guia já paga (R$ 200,00). Não é alterada.");
    expect(screen.queryByRole("button", { name: FORCE })).not.toBeInTheDocument();
    expect(screen.queryByText(/O dono pode corrigir mesmo assim/)).not.toBeInTheDocument();
    expect(bodies).toEqual([{ mode: "dry_run", purchase_ids: [PURCHASE_ID] }]);
  });

  it("shows each guide apart and applies exactly what was simulated with the reason (AC-9)", async () => {
    const bodies = serveRecompute((_, body) => (body.force ? forcedPlan : heldPlan));
    servePurchase(() => (bodies.some((body) => body.mode === "apply") ? moved : held));
    serveNoInvoices();
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await simulateWithReason(user);

    expect(screen.getByText("2 guias mudam. Nada foi alterado ainda.")).toHaveAttribute("role", "status");
    expect(screen.getByText(`Motivo: ${REASON}`)).toBeInTheDocument();
    expect(rowsOf("Funrural retido em 11/2026")).toEqual([
      "OriginalR$ 489,00R$ 489,00",
      "EstornadoR$ 0,00R$ 163,00",
      "PagoR$ 200,00R$ 200,00",
      "A pagarR$ 289,00R$ 126,00",
    ]);
    expect(rowsOf("Funrural retido em 12/2026")).toEqual([
      "OriginalR$ 326,00R$ 489,00",
      "EstornadoR$ 0,00R$ 0,00",
      "PagoR$ 0,00R$ 0,00",
      "A pagarR$ 326,00R$ 489,00",
    ]);
    expect(screen.queryByRole("table", { name: "Guias que não serão alteradas" })).not.toBeInTheDocument();

    const dialog = await openConfirmation(user);
    expect(plain(dialog)).toContain("2 guias mudam:");
    expect(within(dialog).getAllByRole("listitem").map(plain)).toEqual([
      "Funrural retido em 11/2026: saem R$ 163,00, como estorno. A pagar: de R$ 289,00 para R$ 126,00.",
      "Funrural retido em 12/2026: entram R$ 163,00. A pagar: de R$ 326,00 para R$ 489,00.",
    ]);
    expect(plain(dialog)).toContain("O que já foi pago não muda. Não há botão para desfazer");
    expect(bodies).toEqual([
      { mode: "dry_run", purchase_ids: [PURCHASE_ID] },
      { mode: "dry_run", purchase_ids: [PURCHASE_ID], force: true, note: REASON },
    ]);
    await user.click(within(dialog).getByRole("button", { name: "Aplicar a mudança" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Mês do imposto corrigido."));
    expect(bodies[2]).toEqual({
      mode: "apply",
      purchase_ids: [PURCHASE_ID],
      plan_digest: "forced",
      force: true,
      note: REASON,
    });
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Impostos retidos" })).toHaveFocus());
    expect(screen.queryByText("Simulação com o motivo")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: FORCE })).not.toBeInTheDocument();
  });

  it.each([
    [
      "an amount that doesn't fit (AC-10)",
      20_000,
      32_600,
      "held_leaving_settled",
      "R$ 326,00 não cabem no que falta pagar desta guia (R$ 289,00). A guia não muda. Confira com o contador.",
    ],
    [
      "a guide paid in full (AC-11)",
      48_900,
      16_300,
      "emptying_settled_month",
      "Esta guia já foi paga inteira. O imposto fica nela. Confira com o contador.",
    ],
    [
      "parcelas that don't let it out",
      0,
      16_300,
      "held_installments",
      "As parcelas desta guia, ou de outra guia da mesma compra, não deixam tirar o valor. Acerte as parcelas e simule de novo.",
    ],
  ])("offers nothing for %s, and says the server's reason", async (_, paid, amount, outcome, notice) => {
    servePurchase(() => held);
    serveNoInvoices();
    serveRecompute(() => ({
      ...aPlan("held", [anItem(PURCHASE_ID, "2026-11-01", "2026-12-01", amount, outcome)], keptMonths(paid, amount)),
      guides: [aPlanGuide("2026-11-01", figures(48_900, 0, paid), undefined, { held: amount, notice })],
    }));
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await userEvent.click(await screen.findByRole("button", { name: "Simular a mudança" }));

    await screen.findByRole("table", { name: "Guias que não serão alteradas" });
    expect(rowsOf("Guias que não serão alteradas")[0]).toContain(notice);
    expect(screen.queryByRole("button", { name: FORCE })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aplicar a mudança" })).not.toBeInTheDocument();
  });

  it("offers nothing when the month already has a newer guide, nor for a closed month", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    let plan = {
      ...heldPlan,
      guides: [heldPlan.guides[0]!, aPlanGuide("2026-11-01", figures(9_780), undefined, { number: 2 })],
    };
    serveRecompute(() => plan);
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await user.click(await screen.findByRole("button", { name: "Simular a mudança" }));
    await screen.findByRole("table", { name: "Guias que não serão alteradas" });
    expect(screen.queryByRole("button", { name: FORCE })).not.toBeInTheDocument();

    plan = {
      ...aPlan(
        "closed",
        [anItem(PURCHASE_ID, "2026-11-01", "2026-12-01", 16_300, "held_period_closed")],
        keptMonths(20_000),
      ),
      guides: [aPlanGuide("2026-11-01", figures(48_900, 0, 20_000)), aPlanGuide("2026-12-01", figures(32_600))],
    };
    await user.click(screen.getByRole("button", { name: "Simular a mudança" }));
    expect(await screen.findByText("Há um mês fechado nesta mudança. Reabra-o e simule de novo.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: FORCE })).not.toBeInTheDocument();
  });

  it("opens the second guide of a month already paid (AC-12)", async () => {
    servePurchase(() => ({
      ...held,
      competence: "2026-12-01",
      competence_pending: "2026-11-01",
      competence_pending_reason: "held_entering_settled",
    }));
    serveNoInvoices();
    const item = (outcome: string) => anItem(PURCHASE_ID, "2026-12-01", "2026-11-01", 9_780, outcome);
    serveRecompute((_, body) =>
      body.force
        ? {
            ...aPlan("second", [item("forced_move")], []),
            guides: [
              aPlanGuide("2026-11-01", figures(48_900, 0, 48_900)),
              aPlanGuide("2026-11-01", figures(0), figures(9_780), { number: 2, title_id: null, description: null }),
              aPlanGuide("2026-12-01", figures(42_380), figures(42_380, 9_780)),
            ],
          }
        : {
            ...aPlan(
              "held",
              [item("held_entering_settled")],
              [aGuide("2026-11-01", 48_900, 48_900, 48_900, 9_780), aGuide("2026-12-01", 42_380, 42_380, 0, -9_780)],
            ),
            guides: [aPlanGuide("2026-11-01", figures(48_900, 0, 48_900)), aPlanGuide("2026-12-01", figures(42_380))],
          },
    );
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await simulateWithReason(user, "A nota da Maria é de novembro.");

    expect(screen.getByText("Será aberta")).toBeInTheDocument();
    expect(
      screen.getByText("O vencimento aparece depois de aplicar. Ela pode já nascer vencida."),
    ).toBeInTheDocument();
    expect(rowsOf("Funrural retido em 11/2026 (guia 2)")[3]).toBe("A pagarR$ 0,00R$ 97,80");
    expect(screen.queryByRole("table", { name: "Funrural retido em 11/2026" })).not.toBeInTheDocument();
    const dialog = await openConfirmation(user);
    expect(within(dialog).getAllByRole("listitem").map(plain)).toEqual([
      "Funrural retido em 11/2026 (guia 2): é aberta com R$ 97,80.",
      "Funrural retido em 12/2026: saem R$ 97,80, como estorno. A pagar: de R$ 423,80 para R$ 326,00.",
    ]);
  });

  it("asks for the reason before sending anything, and sends a pasted line break as a space (AC-13)", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    const bodies = serveRecompute((_, body) => (body.force ? forcedPlan : heldPlan));
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const field = await openReason(user);

    await user.paste("  \n ");
    await user.click(screen.getByRole("button", { name: WITH_REASON }));
    expect(await screen.findByText("Informe o motivo para mover meses já pagos.")).toBeInTheDocument();
    expect(field).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(field).toHaveFocus());

    await user.clear(field);
    await user.paste("a".repeat(10_001));
    await user.click(screen.getByRole("button", { name: WITH_REASON }));
    expect(await screen.findByText("Use no máximo 10.000 caracteres.")).toBeInTheDocument();
    expect(bodies).toHaveLength(1);

    await user.clear(field);
    await user.paste(" A nota do João\n\né de  dezembro. ");
    await user.click(screen.getByRole("button", { name: WITH_REASON }));
    await screen.findByRole("heading", { level: 3, name: "Simulação com o motivo" });
    expect(bodies[1]).toEqual({ mode: "dry_run", purchase_ids: [PURCHASE_ID], force: true, note: REASON });
  });

  it("puts the API's refusal of the reason in the field, and any other above the buttons", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    serveRecompute(() => heldPlan);
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    const field = await openReason(user);
    await user.paste(REASON);
    failWith("post", RECOMPUTE, 422, apiError("invalid", "O motivo tem caracteres inválidos.", { field: "note" }));
    await user.click(screen.getByRole("button", { name: WITH_REASON }));
    expect(await screen.findByText("O motivo tem caracteres inválidos.")).toBeInTheDocument();
    await waitFor(() => expect(field).toHaveFocus());
    expect(screen.queryByRole("button", { name: "Tentar de novo" })).not.toBeInTheDocument();

    failWith("post", RECOMPUTE, 403, apiError("forbidden", "Você não tem permissão para fazer isso."));
    await user.click(screen.getByRole("button", { name: WITH_REASON }));
    expect(await screen.findByText("Você não tem permissão para fazer isso.")).toBeInTheDocument();
    expect(field).toHaveValue(REASON);

    serveRecompute(() => forcedPlan);
    await user.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 3, name: "Simulação com o motivo" })).toBeInTheDocument();
  });

  it("takes the result away to change the reason, and announces the new simulation", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    const bodies = serveRecompute((_, body) =>
      body.force ? { ...forcedPlan, plan_digest: body.note ?? "" } : heldPlan,
    );
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await simulateWithReason(user);
    const status = screen.getByText("2 guias mudam. Nada foi alterado ainda.");

    await user.click(screen.getByRole("button", { name: "Mudar o motivo" }));
    const field = screen.getByRole("textbox", { name: "Motivo da correção" });
    expect(field).toHaveFocus();
    expect(field).toHaveValue(REASON);
    expect(status).toBeEmptyDOMElement();
    expect(screen.queryByRole("button", { name: "Aplicar a mudança" })).not.toBeInTheDocument();

    await user.clear(field);
    await user.paste("Outro motivo.");
    await user.click(screen.getByRole("button", { name: WITH_REASON }));
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 3, name: "Simulação com o motivo" })).toHaveFocus(),
    );
    expect(screen.getByText("2 guias mudam. Nada foi alterado ainda.")).toBe(status);

    await user.click(within(await openConfirmation(user)).getByRole("button", { name: "Aplicar a mudança" }));
    await waitFor(() => expect(bodies).toHaveLength(4));
    expect(bodies[3]).toMatchObject({ mode: "apply", plan_digest: "Outro motivo.", note: "Outro motivo." });
  });

  it("goes back to the normal simulation, and a new one drops what was forced", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    serveRecompute((_, body) => (body.force ? forcedPlan : heldPlan));
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await openReason(user);
    await user.click(screen.getByRole("button", { name: "Voltar" }));
    expect(screen.getByRole("button", { name: FORCE })).toHaveFocus();
    expect(screen.getByRole("table", { name: "Guias que não serão alteradas" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: FORCE }));
    await user.paste(REASON);
    await user.click(screen.getByRole("button", { name: WITH_REASON }));
    await user.click(await screen.findByRole("button", { name: "Voltar à simulação sem motivo" }));
    expect(screen.getByRole("button", { name: FORCE })).toHaveFocus();
    expect(screen.getByRole("table", { name: "Guias que não serão alteradas" })).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: FORCE }));
    await user.click(screen.getByRole("button", { name: WITH_REASON }));
    await screen.findByRole("heading", { level: 3, name: "Simulação com o motivo" });
    await user.click(screen.getByRole("button", { name: "Simular a mudança" }));
    expect(await screen.findByRole("button", { name: FORCE })).toBeInTheDocument();
    expect(screen.queryByText("Simulação com o motivo")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aplicar a mudança" })).not.toBeInTheDocument();
  });

  it("asks for a new simulation, with the reason kept, when the plan changed", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    serveRecompute((_, body) => (body.force ? forcedPlan : heldPlan));
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await simulateWithReason(user);
    const dialog = await openConfirmation(user);
    failWith("post", RECOMPUTE, 409, apiError("recompute_plan_changed", PLAN_CHANGED));
    await user.click(within(dialog).getByRole("button", { name: "Aplicar a mudança" }));
    expect(await within(dialog).findByText(PLAN_CHANGED)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.getByRole("button", { name: WITH_REASON })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Motivo da correção" })).toHaveValue(REASON);
    expect(screen.queryByText("Simulação com o motivo")).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aplicar a mudança" })).not.toBeInTheDocument();
  });

  it("keeps the result when today's month is closed", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    serveRecompute((_, body) => (body.force ? forcedPlan : heldPlan));
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await simulateWithReason(user);
    const dialog = await openConfirmation(user);
    const message = "O mês 01/2027 está fechado no financeiro.";
    failWith("post", RECOMPUTE, 422, apiError("period_closed", message));
    await user.click(within(dialog).getByRole("button", { name: "Aplicar a mudança" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    expect(
      within(dialog).getByText("O estorno da guia leva a data de hoje. Nada foi alterado."),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.getByRole("button", { name: "Aplicar a mudança" })).toHaveFocus());
    expect(screen.getByText(`Motivo: ${REASON}`)).toBeInTheDocument();
  });

  it("says when not even the reason frees a guide, with nothing to apply", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    serveRecompute((_, body) => (body.force ? { ...heldPlan, plan_digest: "still" } : heldPlan));
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await simulateWithReason(user);

    expect(screen.getByText("Mesmo com o motivo, nenhuma guia muda.")).toHaveAttribute("role", "status");
    const kept = screen.getByRole("list", { name: "Guias que não serão alteradas" });
    expect(plain(kept)).toBe(`Funrural retido em 11/2026Valor que fica: R$ 163,00${NEEDS_REASON}`);
    expect(screen.queryByRole("button", { name: "Aplicar a mudança" })).not.toBeInTheDocument();
  });

  it("says what happens to an undone purchase whose guide keeps its value", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    const undone = (outcome: string) => ({
      ...anItem(PURCHASE_ID, "2026-11-01", "2026-12-01", 16_300, outcome),
      resolved: null,
    });
    const keeps = "O imposto da compra desfeita continua na guia, como Revertido.";
    serveRecompute((_, body) =>
      body.force
        ? { ...forcedPlan, items: [undone("forced_move")], guides: [aPlanGuide("2026-11-01", figures(48_900, 0, 20_000))] }
        : { ...heldPlan, items: [undone("held_leaving_settled")] },
    );
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await simulateWithReason(user);

    expect(screen.getByText(`Nenhuma guia muda de valor. ${keeps}`)).toBeInTheDocument();
    expect(plain(await openConfirmation(user))).toContain(keeps);
  });

  it("has no serious accessibility problem on a phone, in the field, the result and the confirmation", async () => {
    setViewportWidth(390);
    servePurchase(() => held);
    serveNoInvoices();
    serveRecompute((_, body) => (body.force ? forcedPlan : heldPlan));
    const user = userEvent.setup();
    renderPage(<PurchasePage id={PURCHASE_ID} />);
    await openReason(user);
    expect(await seriousAxeViolations()).toEqual([]);
    await user.paste(REASON);
    await user.click(screen.getByRole("button", { name: WITH_REASON }));
    await screen.findByRole("heading", { level: 3, name: "Simulação com o motivo" });
    expect(await seriousAxeViolations()).toEqual([]);
    await openConfirmation(user);
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);
  });

  it("offers nothing to who isn't the owner", async () => {
    servePurchase(() => held);
    serveNoInvoices();
    const bodies = serveRecompute(() => heldPlan);
    renderPage(<PurchasePage id={PURCHASE_ID} />, { membership: restrictedTo("purchase:read") });

    expect(await screen.findByText("Só o dono pode corrigir o mês do imposto.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: FORCE })).not.toBeInTheDocument();
    expect(bodies).toEqual([]);
  });
});
