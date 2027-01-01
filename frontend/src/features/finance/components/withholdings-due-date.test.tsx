import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation, setLocation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aMonthSummary } from "../period-close/test/factories";
import { serveMonths } from "../period-close/test/serve";
import { lastQuery, renderPage } from "../test/helpers";
import {
  MONTH_TITLE_ID,
  PIS_ID,
  aTotal,
  aWithheldAmount,
  aWithholdingTax,
  servePurchaseWithholdings,
  serveWithholdingTaxes,
} from "../test/withholdings";
import { WithholdingsPage } from "./withholdings-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LINK_NAME = "Competência 11/2026 · vence 20/12/2026, abrir a guia do mês";

const november = aWithheldAmount({
  purchased_on: "2026-12-02",
  competence: "2026-11-01",
  due_on: "2026-12-20",
  title_status: "open",
});

const noPayable = aWithheldAmount({
  purchase_id: "01960000-0000-7000-8000-0000000002e3",
  tax_id: PIS_ID,
  tax_name: "PIS",
  rate: "0.2",
  competence: "2026-11-01",
  title_id: null,
  title_status: null,
  due_on: null,
});

function plain(element: HTMLElement): string {
  return (element.textContent ?? "").replace(/ /g, " ");
}

async function firstRows() {
  const table = await screen.findByRole("table", { name: "Impostos retidos no período" });
  return within(table).getAllByRole("row");
}

describe("WithholdingsPage: competence and due date", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/financeiro/impostos-retidos");
    serveWithholdingTaxes([aWithholdingTax()]);
  });

  it("withholding_month_shows_competence_and_due_date", async () => {
    servePurchaseWithholdings(() => [november], [aTotal()]);
    renderPage(<WithholdingsPage />);
    const rows = await firstRows();
    expect(within(rows[0]).getByRole("columnheader", { name: "Competência e vencimento" })).toBeInTheDocument();
    const links = within(rows[1]).getAllByRole("link", { name: LINK_NAME });
    expect(links[0]).toHaveAttribute("href", `/financeiro/contas-a-pagar/${MONTH_TITLE_ID}`);
    expect(plain(links[0])).toContain("Competência 11/2026 · vence 20/12/2026");
    expect(plain(rows[1])).not.toContain("12/2026 ·");
    expect(within(links[0]).getByText("20/12/2026").closest("time")).toHaveAttribute("datetime", "2026-12-20");
    expect(within(rows[1]).getAllByText("Em aberto")[0]).toBeInTheDocument();
    expect(plain(rows[1])).not.toContain("Conta de");
  });

  it("shows the competence alone, with no link, badge, or dash, when the month has no payable", async () => {
    servePurchaseWithholdings(() => [noPayable], [aTotal({ tax_id: PIS_ID, name: "PIS" })]);
    renderPage(<WithholdingsPage />);
    const rows = await firstRows();
    expect(within(rows[1]).queryByRole("link", { name: /Competência/ })).not.toBeInTheDocument();
    expect(within(rows[1]).getAllByText("Competência 11/2026").length).toBeGreaterThan(0);
    expect(plain(rows[1])).not.toContain("vence");
    expect(within(rows[1]).queryByText("Em aberto")).not.toBeInTheDocument();
    expect(within(rows[1]).queryByText("—")).not.toBeInTheDocument();
    await userEvent.click(within(rows[1]).getByRole("button", { name: "Ações do imposto PIS da compra de Pedro" }));
    const menu = await screen.findByRole("menu");
    expect(within(menu).queryByRole("menuitem", { name: "Ver a guia do mês" })).not.toBeInTheDocument();
  });

  it("marks an open month past its date as Vencida and a paid one only as Paga", async () => {
    const overdue = aWithheldAmount({ competence: "2026-01-01", due_on: "2026-02-20", title_status: "partial" });
    const paid = aWithheldAmount({
      purchase_id: "01960000-0000-7000-8000-0000000002e4",
      competence: "2026-01-01",
      due_on: "2026-02-20",
      title_status: "settled",
    });
    servePurchaseWithholdings(() => [overdue, paid], [aTotal()]);
    renderPage(<WithholdingsPage />);
    const rows = await firstRows();
    expect(within(rows[1]).getAllByText("Parcial")[0]).toBeInTheDocument();
    expect(within(rows[1]).getAllByText("Vencida")[0]).toBeInTheDocument();
    expect(within(rows[2]).getAllByText("Paga")[0]).toBeInTheDocument();
    expect(within(rows[2]).queryByText("Vencida")).not.toBeInTheDocument();
  });

  it("names the guide of each amount after the first, with its own situation and what it has a mais (#155, AC-37)", async () => {
    const second = "01960000-0000-7000-8000-0000000004b2";
    servePurchaseWithholdings(
      () => [
        { ...november, title_number: 1, title_status: "settled", title_difference: 16_300 },
        aWithheldAmount({
          ...november,
          purchase_id: "01960000-0000-7000-8000-0000000002e6",
          title_id: second,
          title_number: 2,
          title_difference: 0,
        }),
      ],
      [aTotal()],
    );
    renderPage(<WithholdingsPage />);
    const rows = await firstRows();
    expect(rows).toHaveLength(3);
    expect(within(rows[1]).getAllByRole("link", { name: LINK_NAME })[0]).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${MONTH_TITLE_ID}`,
    );
    expect(within(rows[1]).getAllByText("Paga")[0]).toBeInTheDocument();
    expect(within(rows[1]).getAllByText("R$ 163,00 a mais")[0]).toBeInTheDocument();
    expect(
      within(rows[2]).getAllByRole("link", {
        name: "Competência 11/2026 · guia 2 · vence 20/12/2026, abrir a guia do mês",
      })[0],
    ).toHaveAttribute("href", `/financeiro/contas-a-pagar/${second}`);
    expect(within(rows[2]).queryByText(/a mais$/)).not.toBeInTheDocument();
  });

  it("keeps the two rows of a tax split over two guides apart, each naming its guide (#155, FIN-P7)", async () => {
    const second = "01960000-0000-7000-8000-0000000004b2";
    servePurchaseWithholdings(
      () => [
        { ...november, amount: 16_300, title_number: 1, title_status: "settled" },
        { ...november, amount: 3_260, title_id: second, title_number: 2 },
      ],
      [aTotal({ amount: 19_560 })],
    );
    renderPage(<WithholdingsPage />);
    const rows = await firstRows();
    expect(rows).toHaveLength(3);
    expect(plain(rows[1])).toContain("R$ 163,00");
    expect(plain(rows[2])).toContain("R$ 32,60");
    [MONTH_TITLE_ID, second].forEach((id, index) => {
      const guide = index + 1;
      expect(
        within(rows[guide]).getAllByRole("link", {
          name: `Competência 11/2026 · guia ${guide} · vence 20/12/2026, abrir a guia do mês`,
        })[0],
      ).toHaveAttribute("href", `/financeiro/contas-a-pagar/${id}`);
      expect(
        within(rows[guide]).getByRole("button", {
          name: `Ações do imposto Funrural da compra de Pedro, guia ${guide}`,
        }),
      ).toBeInTheDocument();
    });
  });

  it("never marks an Estornada guide as Vencida (#155)", async () => {
    servePurchaseWithholdings(
      () => [aWithheldAmount({ competence: "2026-01-01", due_on: "2026-02-20", title_status: "reversed" })],
      [aTotal()],
    );
    renderPage(<WithholdingsPage />);
    const rows = await firstRows();
    expect(within(rows[1]).getAllByText("Estornada")[0]).toBeInTheDocument();
    expect(within(rows[1]).queryByText("Vencida")).not.toBeInTheDocument();
  });

  it("marks a pending competence with a focusable badge, its tooltip, and the line under the table", async () => {
    const pending = aWithheldAmount({
      ...november,
      competence_pending: "2026-12-01",
      competence_pending_reason: "awaiting_recompute",
    });
    servePurchaseWithholdings(() => [pending], [aTotal()]);
    renderPage(<WithholdingsPage />);
    const rows = await firstRows();
    const badge = within(rows[1]).getAllByText("Passa para 12/2026")[0];
    expect(badge).toHaveAttribute("tabindex", "0");
    expect(
      screen.getByText("Passa para 12/2026: a nota fiscal indica outro mês, mas o valor ainda não foi movido para ele."),
    ).toBeInTheDocument();
    act(() => badge.focus());
    expect(
      (await screen.findAllByText("Pela nota, o mês é 12/2026. Falta o dono confirmar a mudança.")).length,
    ).toBeGreaterThan(0);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("tooltip")).not.toBeInTheDocument());
  });

  it("says why a tax stayed in a month already paid, without announcing a move (#172, AC-1)", async () => {
    const held = aWithheldAmount({
      ...november,
      competence_pending: "2026-12-01",
      competence_pending_reason: "held_leaving_settled",
    });
    servePurchaseWithholdings(() => [held], [aTotal()]);
    renderPage(<WithholdingsPage />);
    const rows = await firstRows();
    const badge = within(rows[1]).getAllByText("Mantida no mês já pago")[0];
    act(() => badge.focus());
    expect(
      (
        await screen.findAllByText(
          "O imposto desta compra continua em 11/2026, porque a guia desse mês já tinha pagamento. Pela nota, o mês seria 12/2026.",
        )
      ).length,
    ).toBeGreaterThan(0);
    expect(screen.queryByText(/Passa para/)).not.toBeInTheDocument();
  });

  it("reads once per year whether the month is still closed, and stops saying so after the reopening", async () => {
    const reopened = aWithheldAmount({
      ...november,
      competence_pending: "2026-12-01",
      competence_pending_reason: "held_period_closed",
    });
    const closed = aWithheldAmount({
      ...november,
      purchase_id: "01960000-0000-7000-8000-0000000002e6",
      competence: "2026-12-01",
      competence_pending: "2027-01-01",
      competence_pending_reason: "held_period_closed",
    });
    const months = serveMonths((year) =>
      year === 2026
        ? [aMonthSummary({ month: "2026-12" }), aMonthSummary({ month: "2026-11", state: "reopened" })]
        : [aMonthSummary({ month: "2027-01", state: "closed" })],
    );
    servePurchaseWithholdings(() => [reopened, closed], [aTotal()]);
    renderPage(<WithholdingsPage />);
    const rows = await firstRows();
    expect((await within(rows[1]).findAllByText("Passa para 12/2026"))[0]).toBeInTheDocument();
    expect((await within(rows[2]).findAllByText("Mês fechado"))[0]).toBeInTheDocument();
    expect(
      screen.getByText("Passa para 12/2026: a nota fiscal indica outro mês, mas o valor ainda não foi movido para ele."),
    ).toBeInTheDocument();
    expect(months.queries.map((query) => query.get("year")).sort()).toEqual(["2026", "2027"]);
  });

  it("keeps the sentence as plain text for a member who cannot read the contas", async () => {
    servePurchaseWithholdings(() => [november], [aTotal()]);
    renderPage(<WithholdingsPage />, { membership: restrictedTo("purchase:read") });
    const rows = await firstRows();
    expect(within(rows[1]).queryByRole("link", { name: /Competência/ })).not.toBeInTheDocument();
    expect(plain(rows[1])).toContain("Competência 11/2026 · vence 20/12/2026");
    expect(plain(rows[1])).not.toContain("abrir a guia do mês");
  });

  it("asks by competence by default and by purchase date through the URL", async () => {
    const served = servePurchaseWithholdings(() => [november], [aTotal()]);
    renderPage(<WithholdingsPage />);
    await firstRows();
    expect(lastQuery(served).get("period")).toBe("competence");
    await userEvent.click(screen.getByRole("combobox", { name: "Período por: Competência" }));
    await userEvent.click(await screen.findByRole("option", { name: "Data da compra" }));
    await waitFor(() => expect(lastQuery(served).get("period")).toBe("purchased_on"));
    expect(screen.getByRole("combobox", { name: "Período por: Data da compra" })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Limpar filtros" }));
    await waitFor(() => expect(lastQuery(served).get("period")).toBe("competence"));
  });

  it("reads the purchase date choice from the URL", async () => {
    const served = servePurchaseWithholdings(() => [november], [aTotal()]);
    renderPage(<WithholdingsPage />, { searchParams: "?por=compra" });
    await firstRows();
    expect(lastQuery(served).get("period")).toBe("purchased_on");
    expect(screen.getByRole("combobox", { name: "Período por: Data da compra" })).toBeInTheDocument();
  });

  it("shows the month as the card's last item on a phone, with the pending sentence printed and the helper in the sheet", async () => {
    setViewportWidth(360);
    const pending = aWithheldAmount({ ...november, competence_pending: "2026-12-01" });
    servePurchaseWithholdings(() => [pending], [aTotal()]);
    renderPage(<WithholdingsPage />);
    const item = (await screen.findByRole("link", { name: "Pedro" })).closest("li");
    expect(item).not.toBeNull();
    if (!item) return;
    expect(within(item).getByRole("link", { name: LINK_NAME })).toBeInTheDocument();
    expect(
      within(item).getByText("As notas fiscais indicam a competência 12/2026, mas esta compra ainda não foi movida para lá."),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Filtros" }));
    const sheet = await screen.findByRole("dialog");
    expect(within(sheet).getByRole("combobox", { name: "Período por: Competência" })).toHaveAccessibleDescription(
      "Competência é o mês da nota fiscal.",
    );
  });

  it("has no serious or critical axe violation with the month, a month without payable, and a pending one", async () => {
    servePurchaseWithholdings(
      () => [
        november,
        noPayable,
        aWithheldAmount({
          ...november,
          purchase_id: "01960000-0000-7000-8000-0000000002e5",
          competence_pending: "2026-12-01",
        }),
      ],
      [aTotal(), aTotal({ tax_id: PIS_ID, name: "PIS" })],
    );
    renderPage(<WithholdingsPage />);
    await firstRows();
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
