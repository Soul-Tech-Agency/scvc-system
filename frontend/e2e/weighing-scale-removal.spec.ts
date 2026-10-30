import { expect, test } from "@playwright/test";

import { aTicket } from "@/features/weighing/test/factories";
import { pageOf } from "@/test/factories";

import { expectAccessible, openAs, tickets, weighing } from "./weighing-mock";

const EPISODE = "01960000-0000-7000-8000-000000000e01";

function episode(kept: boolean) {
  return {
    id: EPISODE,
    status: kept ? ("kept" as const) : ("open" as const),
    detected_at: "2026-10-29T14:20:05Z",
    removed_at_scale_at: null,
    kept_at: kept ? "2026-10-29T15:00:00Z" : null,
    kept_by_user_id: kept ? "01960000-0000-7000-8000-000000000001" : null,
    kept_by_name: kept ? "Ana Souza" : null,
    returned_at: null,
  };
}

const removedTicket = (kept: boolean) =>
  aTicket({
    id: "t9",
    scale_code: "48999",
    stock_status: "rejected",
    stock_movement_id: null,
    scale_removal: episode(kept),
    scale_removals: [episode(kept)],
  });

function removalApi() {
  const state = { kept: false, keeps: 0, filters: [] as string[] };
  return {
    state,
    handlers: weighing({
      "GET /tickets": (request) => {
        const query = new URL(request.url()).searchParams;
        if (query.get("per_page") === "1") return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0 } } };
        state.filters.push(query.get("removed_at_scale") ?? "");
        const rows = query.get("removed_at_scale") === "true" && state.kept ? [] : [removedTicket(state.kept), ...tickets];
        return { status: 200, body: pageOf(rows, 20) };
      },
      "GET /tickets/*": (_request, [id]) =>
        id === "t9" ? { status: 200, body: { data: removedTicket(state.kept) } } : { status: 404 },
      "POST /tickets/*/scale-removal/keep": () => {
        state.kept = true;
        state.keeps += 1;
        return { status: 200, body: { data: removedTicket(true) } };
      },
    }),
  };
}

test.describe("Ticket removed at the scale", () => {
  test("finds the ticket by the filter, reads the banner, and keeps it in the system", async ({ page }) => {
    const { state, handlers } = removalApi();
    await openAs(page, "/balanca/tickets?excluido=true&periodo=todos", handlers);

    const row = page.getByRole("row", { name: /48999/ }).or(page.getByRole("listitem").filter({ hasText: "48999" })).first();
    await expect(row.getByText("Excluído na balança")).toBeVisible();
    expect(state.filters).toContain("true");

    await page.goto("/balanca/tickets/t9");
    const banner = page.locator("[data-slot='alert']").filter({ hasText: "foi excluído na balança" });
    await expect(banner).toHaveAttribute("role", "status");
    await expect(banner).toContainText("em 29/10/2026 11:20 e continua no sistema. Confira se ele deve ser removido ou corrigido.");
    await expect(banner.getByRole("button", { name: "Remover ticket" })).toBeVisible();
    await expect(banner.getByRole("link", { name: "Corrigir" })).toBeVisible();
    await expectAccessible(page);

    await banner.getByRole("button", { name: "Manter no sistema" }).click();

    await expect(page.getByText("Ticket mantido no sistema.")).toBeVisible();
    await expect(banner).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 1, name: "Ticket 48999" })).toBeFocused();
    await expect(page.getByText("Mantido no sistema por Ana Souza em 29/10/2026 12:00.")).toBeVisible();
    expect(state.keeps).toBe(1);
    await expectAccessible(page);
  });
});
