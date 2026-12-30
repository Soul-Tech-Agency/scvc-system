import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";

import { farmCompany, renderPage } from "@/features/finance/test/helpers";
import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { RecomputePlan } from "../lib/funrural";
import { MONTH, aMonthDetail } from "../test/factories";
import { apiError, closeHttp, serveMonth } from "../test/serve";
import { MonthPage } from "./month-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const TAX = "0a100000-0000-4000-8000-000000000001";
const FREE = "0a200000-0000-4000-8000-000000000001";
const PAID = "0a200000-0000-4000-8000-000000000002";
const ELSEWHERE = "0a200000-0000-4000-8000-000000000003";

type Item = RecomputePlan["items"][number];
type Month = RecomputePlan["months"][number];

function anItem(purchaseId: string, competence: string, resolved: string, amount: number, outcome = "move"): Item {
  return {
    purchase_id: purchaseId,
    purchased_on: "2026-07-10",
    producer_id: "0a300000-0000-4000-8000-000000000001",
    producer_name: "João da Silva",
    competence,
    resolved,
    source: "document",
    warnings: [],
    amounts: [{ tax_id: TAX, tax_name: "Funrural", amount }],
    outcome,
  };
}

function aGuide(month: string, before: number, after: number, settled = 0, heldDifference = 0): Month {
  return {
    tax_id: TAX,
    tax_name: "Funrural",
    month,
    withheld_before: before,
    withheld_after: after,
    payable_id: null,
    payable_before: before,
    payable_after: after,
    settled,
    overpaid_after: 0,
    held_difference: heldDifference,
  };
}

function aPlan(digest: string, items: Item[], months: Month[]): RecomputePlan {
  return {
    mode: "dry_run",
    plan_digest: digest,
    items,
    months,
    ignored_notes: [],
    link_suggestions: [],
    summary: {
      moves: items.length,
      forced: 0,
      held: 0,
      emptying: 0,
      held_installments: 0,
      competence_only: 0,
      issue_date_unknown: 0,
      pending_cleared: 0,
    },
  };
}

type Body = { mode: string; purchase_ids?: string[]; plan_digest?: string; force?: boolean };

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

function serveRecompute(plan: (ids: string[] | undefined) => RecomputePlan = planFor): Body[] {
  const bodies: Body[] = [];
  server.use(
    closeHttp.post("/purchase-withholdings/recompute-competence", async ({ request, response }) => {
      const body = (await request.json()) as Body;
      bodies.push(body);
      return response(200).json({ data: plan(body.purchase_ids) });
    }),
  );
  return bodies;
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
    const bodies = serveRecompute();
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

  it("shows the refusal when the data changed since the simulation", async () => {
    serveMonth(() => aMonthDetail({ state: "reopened" }));
    serveRecompute();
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
    await user.click(within(dialog).getByRole("button", { name: "Aplicar recálculo" }));
    expect(await within(dialog).findByText(message)).toBeInTheDocument();
  });

  it.each([
    ["a member", { membership: restrictedTo("account:read") }, "reopened"],
    ["a farm", { company: farmCompany }, "reopened"],
    ["a month not reopened", {}, "open"],
  ] as const)("is not shown to %s", async (_, options, state) => {
    serveMonth(() => aMonthDetail({ state }));
    renderPage(<MonthPage month={MONTH} />, options);
    expect(await screen.findByRole("heading", { name: "O que este mês trava" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Simular recálculo" })).not.toBeInTheDocument();
  });
});
