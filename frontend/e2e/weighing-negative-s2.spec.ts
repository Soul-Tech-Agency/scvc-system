import { expect, test } from "@playwright/test";

import { aTicket } from "@/features/weighing/test/factories";
import { aStockBalance, pageOf } from "@/test/factories";

import { skipToContent, tabTo } from "./support/keyboard";
import { expectAccessible, isPhone, openAs, rejected, reverted, weighing } from "./weighing-mock";

const STALE_START = "O estoque recusou este ticket pela regra antiga";
const seedRefused = aTicket({ ...rejected, id: "t3" });
const overdrawn = aTicket({
  id: "t8",
  direction: "outbound",
  stock_negative_balance: { harvest_id: "h2", harvest_name: "Milho 2026", quantity_kg: "-2540.5" },
});

test.describe("Ticket that left a balance below zero", () => {
  test("offers the transfer that covers it and the balance, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await openAs(
      page,
      `/balanca/tickets/${overdrawn.id}`,
      weighing({
        "GET /tickets/*": () => ({ status: 200, body: { data: overdrawn } }),
        "GET /stock-balances": () => ({
          status: 200,
          body: pageOf([aStockBalance({ quantity: -2_540_500, negative: true })], 1),
        }),
      }),
    );

    await expect(page.getByText("O saldo do produtor ficou negativo")).toBeVisible();
    const cover = page.getByRole("link", { name: "Registrar transferência" });
    await expect(cover).toHaveAttribute("href", /&quantidade=2540500$/);
    await expect(page.getByRole("link", { name: "Ver saldo" })).toBeVisible();
    if (isPhone(page)) expect((await cover.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(43);
    await expectAccessible(page);
  });
});

test.describe("Ticket refused by the old balance rule (negative balance of any product)", () => {
  test("shows the old-rule text, Relançar as the primary action, no sale shortcut, and re-sends by keyboard", { tag: "@visual" }, async ({ page }) => {
    let sent = 0;
    await openAs(
      page,
      `/balanca/tickets/${seedRefused.id}`,
      weighing({
        "POST /tickets/*/repost": () => {
          sent += 1;
          return { status: 200, body: { data: { ...reverted, id: seedRefused.id, stock_status: "requested" } } };
        },
      }),
    );

    const block = page.getByRole("heading", { level: 2, name: "Situação no estoque: Recusado pelo estoque" }).locator("xpath=ancestor::*[@data-slot='alert']");
    await expect(block).toContainText(STALE_START);
    await expect(block).not.toContainText(/só grão|comprar a diferença/i);
    await expect(page.getByRole("link", { name: "Registrar a venda" })).toHaveCount(0);
    const relaunch = block.getByRole("button", { name: "Relançar no estoque" });
    await expect(relaunch).toBeVisible();
    await expect(relaunch).toHaveAttribute("data-variant", "default");
    if (isPhone(page)) expect((await relaunch.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(43);
    await expectAccessible(page);

    await relaunch.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: `Relançar o ticket ${seedRefused.scale_code} no estoque?` });
    await expect(dialog).toContainText("o saldo do parceiro não podia ficar negativo (regra antiga).");
    await dialog.getByRole("button", { name: "Relançar no estoque" }).focus();
    await page.keyboard.press("Enter");
    await expect.poll(() => sent).toBe(1);
  });

  test("the primary button is reached by keyboard from the top of the page", async ({ page }) => {
    await openAs(page, `/balanca/tickets/${seedRefused.id}`);
    await skipToContent(page);
    await tabTo(page, page.getByRole("button", { name: "Relançar no estoque" }));
    await expect(page.getByRole("button", { name: "Relançar no estoque" })).toBeFocused();
  });
});
