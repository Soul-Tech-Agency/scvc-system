import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { farmCompany, renderPage } from "@/features/finance/test/helpers";
import { notify } from "@/lib/notify";
import { setViewportWidth } from "@/test/match-media";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { RecomputePlan } from "../lib/funrural";
import { MONTH, aMonthDetail } from "../test/factories";
import { aGuide, aPlan, aPlanGuide, anItem, figures } from "../test/recompute";
import { apiError, closeHttp, serveMonth, serveRecompute } from "../test/serve";
import { MonthPage } from "./month-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const FREE = "0a200000-0000-4000-8000-000000000001";
const PAID = "0a200000-0000-4000-8000-000000000002";
const ELSEWHERE = "0a200000-0000-4000-8000-000000000003";

const free = anItem(FREE, "2026-07-01", "2026-08-01", 10_000);
const paid = anItem(PAID, "2026-07-01", "2026-06-01", 3_000, "held_entering_settled");

function planFor(ids: string[] | undefined): RecomputePlan {
  if (!ids) return aPlan("all", [free, paid, anItem(ELSEWHERE, "2026-03-01", "2026-04-01", 900)], []);
  return aPlan("both", [free, paid], [
    aGuide("2026-06-01", 50_000, 50_000, 20_000, 3_000),
    aGuide("2026-07-01", 40_000, 30_000, 0, -3_000),
    aGuide("2026-08-01", 5_000, 15_000),
  ]);
}

function rowsOf(table: HTMLElement): string[] {
  return within(table)
    .getAllByRole("row")
    .slice(1)
    .map((row) =>
      within(row)
        .getAllByRole("cell")
        .map((cell) => (cell.textContent ?? "").replace(/\u00a0/g, " "))
        .join(" | "),
    );
}

afterEach(() => {
  vi.restoreAllMocks();
});

describe("the Funrural recompute of a reopened month", () => {
  it("shows what changes, never touches a guide already paid, and applies only after the confirmation", async () => {
    serveMonth(() => aMonthDetail({ state: "reopened" }));
    const bodies = serveRecompute(planFor);
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);

    await user.click(await screen.findByRole("button", { name: "Simular recálculo" }));

    const changed = rowsOf(await screen.findByRole("table", { name: "Guias que mudam" }));
    expect(changed[0]).toMatch(/^Funrural de 07\/2026 \| R\$ 400,00 \| R\$ 300,00 \| .*100,00$/);
    expect(changed[1]).toBe("Funrural de 08/2026 | R$ 50,00 | R$ 150,00 | R$ 100,00");
    const kept = rowsOf(screen.getByRole("table", { name: "Guias que não serão alteradas" }));
    expect(kept[0]).toBe(
      "Funrural de 06/2026 | R$ 500,00 | R$ 530,00 | R$ 30,00 | Guia já paga (R$ 200,00). Não é alterada.",
    );
    expect(kept[1]).toContain("mexeria em uma guia já paga");
    expect(bodies).toEqual([
      { mode: "dry_run" },
      { mode: "dry_run", purchase_ids: [FREE, PAID] },
    ]);

    await user.click(screen.getByRole("button", { name: "Aplicar recálculo" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Aplicar o recálculo do Funrural?" });
    expect((dialog.textContent ?? "").replace(/\u00a0/g, " ")).toContain(
      "2 guias mudam de valor, como mostrado na página. De outros meses abertos, também mudam: Funrural de 08/2026, de R$ 50,00 para R$ 150,00. Guias já pagas, mesmo em parte, não são alteradas.",
    );
    expect(bodies).toHaveLength(2);
    await user.click(within(dialog).getByRole("button", { name: "Aplicar recálculo" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Funrural recalculado."));
    expect(bodies[2]).toEqual({ mode: "apply", purchase_ids: [FREE, PAID], plan_digest: "both" });
    await waitFor(() => expect(screen.queryByRole("table", { name: "Guias que mudam" })).not.toBeInTheDocument());
  });

  it("serves an open month too, saying when to use it (#172, AC-6)", async () => {
    serveMonth(() => aMonthDetail({ state: "open" }));
    const bodies = serveRecompute(planFor);
    renderPage(<MonthPage month={MONTH} />);

    expect(await screen.findByRole("heading", { level: 2, name: "Funrural deste mês" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Use quando o imposto de uma compra ficou no mês errado. Simule para ver o que mudaria nas guias. Nada é alterado antes de você confirmar.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Simular recálculo" }));
    expect(await screen.findByRole("table", { name: "Guias que mudam" })).toBeInTheDocument();
    expect(bodies).toEqual([{ mode: "dry_run" }, { mode: "dry_run", purchase_ids: [FREE, PAID] }]);
  });

  it("lists each guide with its values on a phone", async () => {
    setViewportWidth(360);
    serveMonth(() => aMonthDetail({ state: "reopened" }));
    serveRecompute(planFor);
    renderPage(<MonthPage month={MONTH} />);
    await userEvent.click(await screen.findByRole("button", { name: "Simular recálculo" }));

    const itemsOf = (name: string) =>
      within(screen.getByRole("list", { name }))
        .getAllByRole("listitem")
        .map((item) => (item.textContent ?? "").replace(/\u00a0/g, " "));
    await screen.findByRole("list", { name: "Guias que mudam" });
    expect(itemsOf("Guias que mudam")[1]).toBe("Funrural de 08/2026AntesR$ 50,00DepoisR$ 150,00DiferençaR$ 100,00");
    expect(itemsOf("Guias que não serão alteradas")[0]).toBe(
      "Funrural de 06/2026HojeR$ 500,00Pelo recálculoR$ 530,00DiferençaR$ 30,00MotivoGuia já paga (R$ 200,00). Não é alterada.",
    );
    expect(screen.queryByRole("table", { name: "Guias que mudam" })).not.toBeInTheDocument();
  });

  it("offers nothing to apply when only a paid guide would change", async () => {
    serveMonth(() => aMonthDetail({ state: "reopened" }));
    const bodies = serveRecompute(() =>
      aPlan("paid", [paid], [
        aGuide("2026-06-01", 50_000, 50_000, 20_000, 3_000),
        aGuide("2026-07-01", 40_000, 40_000, 0, -3_000),
      ]),
    );
    renderPage(<MonthPage month={MONTH} />);
    await userEvent.click(await screen.findByRole("button", { name: "Simular recálculo" }));

    expect(await screen.findByRole("table", { name: "Guias que não serão alteradas" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Aplicar recálculo" })).not.toBeInTheDocument();
    expect(bodies).toHaveLength(2);
  });

  it("asks nothing more when no purchase of the month changes", async () => {
    serveMonth(() => aMonthDetail({ state: "reopened" }));
    const bodies = serveRecompute(() => aPlan("all", [anItem(ELSEWHERE, "2026-03-01", "2026-04-01", 900)], []));
    renderPage(<MonthPage month={MONTH} />);
    await userEvent.click(await screen.findByRole("button", { name: "Simular recálculo" }));

    expect(await screen.findByText("Nenhuma guia muda. O Funrural deste mês já está certo.")).toBeInTheDocument();
    expect(bodies).toEqual([{ mode: "dry_run" }]);
  });

  it("shows the refusal when the data changed since the simulation, and reads the month again", async () => {
    const month = serveMonth(() => aMonthDetail({ state: "reopened" }));
    serveRecompute(planFor);
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Simular recálculo" }));
    await user.click(await screen.findByRole("button", { name: "Aplicar recálculo" }));
    const message = "Os dados mudaram desde a simulação. Simule de novo antes de aplicar.";
    server.use(
      closeHttp.post("/purchase-withholdings/recompute-competence", ({ response }) =>
        response(409).json(apiError("recompute_plan_changed", message)),
      ),
    );
    const dialog = await screen.findByRole("alertdialog");
    const before = month.requests;
    await user.click(within(dialog).getByRole("button", { name: "Aplicar recálculo" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
    await waitFor(() => expect(month.requests).toBeGreaterThan(before));
  });

  it.each([
    ["a member", { membership: restrictedTo("account:read") }, "reopened"],
    ["a farm", { company: farmCompany }, "reopened"],
    ["a closed month", {}, "closed"],
  ] as const)("is not shown to %s", async (_, options, state) => {
    serveMonth(() => aMonthDetail({ state }));
    renderPage(<MonthPage month={MONTH} />, options);
    expect(await screen.findByRole("heading", { name: "O que este mês trava" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Simular recálculo" })).not.toBeInTheDocument();
  });
});

describe("the Funrural of the month corrected even with a guide already paid (#172, slice 5)", () => {
  const CLOSED = "0a200000-0000-4000-8000-000000000004";
  const leaving = (id: string, amount: number, outcome: string) =>
    anItem(id, "2026-07-01", "2026-08-01", amount, outcome);

  it("simulates and applies every purchase of the normal simulation with the one reason", async () => {
    serveMonth(() => aMonthDetail({ state: "open" }));
    const closed = anItem(CLOSED, "2026-07-01", "2026-05-01", 1_000, "held_period_closed");
    const bodies = serveRecompute((_, body) => ({
      ...aPlan(
        body.force ? "forced" : "held",
        [leaving(FREE, 16_300, body.force ? "forced_move" : "held_leaving_settled"), closed],
        [aGuide("2026-07-01", 48_900, 48_900, 20_000, -17_300)],
      ),
      guides: body.force
        ? [
            aPlanGuide("2026-07-01", figures(48_900, 0, 20_000), figures(48_900, 16_300, 20_000)),
            aPlanGuide("2026-08-01", figures(32_600), figures(48_900)),
          ]
        : [aPlanGuide("2026-07-01", figures(48_900, 0, 20_000), undefined, { held: 16_300, notice: "Fica." })],
    }));
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Simular recálculo" }));
    await user.click(await screen.findByRole("button", { name: "Corrigir mesmo com guia paga" }));
    await user.paste("Notas conferidas com o contador.");
    await user.click(screen.getByRole("button", { name: "Simular com o motivo" }));

    expect(await screen.findByText("2 guias mudam. Nada foi alterado ainda.")).toBeInTheDocument();
    expect(screen.getAllByText("Há um mês fechado nesta mudança. Reabra-o e simule de novo.")).toHaveLength(1);
    await user.click(screen.getByRole("button", { name: "Aplicar recálculo" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Corrigir mesmo com guia paga?" });
    expect(within(dialog).getAllByRole("listitem")).toHaveLength(2);
    await user.click(within(dialog).getByRole("button", { name: "Aplicar recálculo" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Funrural recalculado."));
    const forced = { purchase_ids: [FREE, CLOSED], force: true, note: "Notas conferidas com o contador." };
    expect(bodies.slice(2)).toEqual([
      { mode: "dry_run", ...forced },
      { mode: "apply", plan_digest: "forced", ...forced },
    ]);
    await waitFor(() => expect(screen.getByRole("heading", { level: 2, name: "Funrural deste mês" })).toHaveFocus());
  });

  it("says that the purchases leave a guide together, with the way to correct only one", async () => {
    serveMonth(() => aMonthDetail({ state: "open" }));
    const notice =
      "R$ 489,00 não cabem no que falta pagar desta guia (R$ 289,00). A guia não muda. Confira com o contador.";
    let guides: RecomputePlan["guides"] = [
      aPlanGuide("2026-07-01", figures(48_900, 0, 20_000), undefined, { held: 48_900, notice }),
    ];
    serveRecompute(() => ({
      ...aPlan(
        "together",
        [leaving(FREE, 16_300, "emptying_settled_month"), leaving(PAID, 32_600, "emptying_settled_month")],
        [aGuide("2026-07-01", 48_900, 48_900, 20_000, -48_900)],
      ),
      guides,
    }));
    const user = userEvent.setup();
    renderPage(<MonthPage month={MONTH} />);
    await user.click(await screen.findByRole("button", { name: "Simular recálculo" }));

    const kept = await screen.findByRole("table", { name: "Guias que não serão alteradas" });
    expect(rowsOf(kept)[0]).toContain(notice);
    expect(rowsOf(kept)[0]).toContain("Aqui as compras saem juntas. Para corrigir uma só, abra a compra.");
    expect(within(kept).getByRole("link", { name: "Ver os impostos retidos de 07/2026" })).toHaveAttribute(
      "href",
      "/financeiro/impostos-retidos?periodo=personalizado&de=2026-07-01&ate=2026-07-31",
    );
    expect(screen.queryByRole("button", { name: "Corrigir mesmo com guia paga" })).not.toBeInTheDocument();

    guides = undefined;
    await user.click(screen.getByRole("button", { name: "Simular recálculo" }));
    await waitFor(() =>
      expect(rowsOf(screen.getByRole("table", { name: "Guias que não serão alteradas" }))[0]).toContain(
        "Guia já paga (R$ 200,00). Não é alterada.",
      ),
    );
    expect(screen.queryByText(/Aqui as compras saem juntas/)).not.toBeInTheDocument();
  });
});
