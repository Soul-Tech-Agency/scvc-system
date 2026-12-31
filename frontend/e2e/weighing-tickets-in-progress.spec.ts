import { expect, test } from "@playwright/test";

import { anOpenTicket } from "@/features/weighing/test/factories";
import { pageOf } from "@/test/factories";

import { expectAccessible, openAs, weighing } from "./weighing-mock";

test("the tickets in progress: nothing before the first report, then the trucks at the scale", { tag: "@visual" }, async ({ page }) => {
  let reportedAt: string | null = null;
  const open = [
    anOpenTicket(),
    anOpenTicket({
      external_id: "9102",
      scale_code: "48301",
      direction: "outbound",
      situation: "awaiting_final_weight",
      producer_name: null,
      customer_name: "Cliente Um",
      reported_at: "2026-10-13T17:30:00Z",
    }),
  ];
  await openAs(
    page,
    "/balanca/tickets",
    weighing({ "GET /open-tickets": () => ({ status: 200, body: { ...pageOf(reportedAt ? open : [], 100), last_reported_at: reportedAt } }) }),
  );
  const block = page.getByRole("region", { name: /^Em andamento na balança/ });

  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
  await page.waitForLoadState("networkidle");
  await expect(block).toHaveCount(0);

  reportedAt = "2026-10-13T17:30:00Z";
  await page.reload();

  await expect(block.getByRole("heading", { name: "Em andamento na balança (2)" })).toBeVisible();
  await expect(block.getByRole("listitem").first()).toContainText("Pesando");
  await expect(block.getByRole("listitem").last()).toContainText("Atualizado pela balança em 13/10/2026 14:30");
  await expect(block.getByRole("link")).toHaveCount(0);
  await expectAccessible(page);
});
