import { expect, test } from "@playwright/test";

import { aTicketProduct, anOwnExitTicket, type TicketFixture } from "@/features/weighing/test/factories";
import type { components } from "@/lib/api/schema";
import { pageOf } from "@/test/factories";

import type { Handlers } from "./support/mock-api";
import { expectAccessible, isPhone, openAs, weighing } from "./weighing-mock";

type Load = components["schemas"]["RefusedTicketData"];

const TITLE = "Cargas recusadas pelo estoque";
const PATH = "/balanca/tickets/recusados";

function aLoad(ticket: TicketFixture, load: Partial<Omit<Load, "ticket">> = {}): Load {
  return {
    ticket: anOwnExitTicket({
      stock_status: "rejected",
      stock_rejection: "insufficient_stock",
      product: aTicketProduct({ product_name: "Milho em grão para ração de confinamento" }),
      ...ticket,
    }),
    can_repost: true,
    repost_blocker: null,
    balance_kg: "9000",
    balance_after_kg: "-8460",
    balance_harvests: [{ harvest_id: null, harvest_name: null }],
    ...load,
  };
}

const lacking = { can_repost: false, repost_blocker: "insufficient_stock" };
const loads = [
  aLoad({ id: "r3", scale_code: "48230" }, lacking),
  aLoad({ id: "r2", scale_code: "48229" }),
  aLoad({ id: "r1", scale_code: "47002", closed_month: "2026-09" }, lacking),
];

function refused(served: () => Load[], extra: Handlers = {}): Handlers {
  return {
    "GET /tickets/refused": () => ({ status: 200, body: pageOf(served()) }),
    ...weighing(extra),
  };
}

test.describe(TITLE, () => {
  test("says why each load is out and what the balance would be, at any width", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, PATH, refused(() => loads));

    const main = page.getByRole("main");
    await expect(main).toContainText(
      "Quando foi recusada: o estoque da companhia não podia ficar negativo (regra antiga).",
    );
    await expect(main).toContainText("Hoje o estoque recusaria de novo: falta saldo.");
    await expect(page.getByRole("region", { name: "De mês fechado" })).toContainText("O mês 09/2026 está fechado.");
    await expectAccessible(page);
    if (isPhone(page)) {
      await page.setViewportSize({ width: 320, height: 640 });
      await expectAccessible(page);
      const button = page.getByRole("button", { name: "Relançar o ticket 48229" });
      expect((await button.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(43);
    }
  });

  test("opens from the tickets and posts one load by keyboard", async ({ page }) => {
    let served = loads;
    const bodies: unknown[] = [];
    await openAs(
      page,
      "/balanca/tickets",
      refused(() => served, {
        "GET /scale-reviews/summary": () => ({
          status: 200,
          body: {
            data: {
              can_decide: true,
              removals: 0,
              changes: 0,
              reasons_pending: 0,
              months_closed: 0,
              awaiting_links: 0,
              rejected: 2,
              possible_duplicates: 0,
            },
          },
        }),
        "GET /tickets/*": () => ({ status: 200, body: { data: { ...loads[1].ticket, stock_status: "posted" } } }),
        "POST /tickets/*/repost": (request) => {
          bodies.push(request.postDataJSON());
          served = [loads[0], loads[2]];
          return { status: 200, body: { data: { ...loads[1].ticket, stock_status: "requested", stock_rejection: null } } };
        },
      }),
    );

    await page.getByRole("link", { name: "Recusados pelo estoque (2)" }).press("Enter");
    const heading = page.getByRole("heading", { level: 1, name: TITLE });
    await expect(heading).toBeVisible();
    await page.getByRole("button", { name: "Relançar o ticket 48229" }).press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Relançar o ticket 48229 no estoque?" });
    await expect(dialog).toContainText("Saldo hoje: 9.000 kg. Depois, só com esta: −8.460 kg.");
    await expect(dialog).toContainText("O estoque da companhia pode ficar negativo, e a carga vira venda.");
    await expectAccessible(page);

    await dialog.getByRole("button", { name: "Relançar", exact: true }).press("Enter");
    await expect(dialog).toBeHidden();
    await expect(heading).toBeFocused();
    expect(bodies).toEqual([{}]);
    await expect(page.getByText("Ticket 48229 foi lançado no estoque.")).toBeVisible({ timeout: 15_000 });
    await expect(page.getByRole("button", { name: "Relançar o ticket 48229" })).toHaveCount(0);
  });
});
