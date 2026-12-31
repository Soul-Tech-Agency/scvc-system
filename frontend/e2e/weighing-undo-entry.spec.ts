import { expect, test } from "@playwright/test";

import { aTicket, anEntryReversal, anEntryUse } from "@/features/weighing/test/factories";

import type { Handlers } from "./support/mock-api";
import { expectAccessible, isPhone, openAs, weighing } from "./weighing-mock";

const entry = aTicket({ id: "t1", stock_rejection: "insufficient_stock" });
const preview = anEntryReversal({
  uses: [
    anEntryUse(),
    anEntryUse({
      kind: "withdrawal",
      movement_id: "m2",
      purchase_id: null,
      quantity: 600_000,
      description: "Retirada de Milho em grão para ração de confinamento, Ana",
    }),
  ],
  uses_total: 2,
});

function used(extra: Handlers = {}): Handlers {
  return weighing({
    "GET /tickets/*": () => ({ status: 200, body: { data: entry } }),
    "GET /movements/*/reversal-preview": () => ({ status: 200, body: { data: preview } }),
    ...extra,
  });
}

test.describe("Undoing an entry whose grain was already used", () => {
  test("says what will happen, at any width", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets/t1/desfazer", used());

    const main = page.getByRole("main");
    await expect(main).toContainText("A compra e o pagamento não são desfeitos.");
    await expect(main).toContainText("Ana fica devendo 450,00 sc.");
    await expectAccessible(page);
    if (isPhone(page)) {
      await page.setViewportSize({ width: 320, height: 640 });
      await expectAccessible(page);
      const accept = await page.getByRole("button", { name: "Aceitar" }).boundingBox();
      const cancel = await page.getByRole("button", { name: "Cancelar" }).boundingBox();
      expect(accept?.height ?? 0).toBeGreaterThanOrEqual(43);
      expect(accept?.y ?? 0).toBeLessThan(cancel?.y ?? 0);
    }
  });

  test("goes from the refused undo to the end by keyboard", async ({ page }) => {
    let ticket = entry;
    const calls: unknown[] = [];
    await openAs(
      page,
      "/balanca/tickets/t1",
      used({
        "GET /tickets/*": () => ({ status: 200, body: { data: ticket } }),
        "POST /movements/*/reversal-acceptance": (request) => {
          calls.push(request.postDataJSON());
          return { status: 204 };
        },
        "POST /tickets/*/revert": (request) => {
          calls.push(request.postDataJSON());
          ticket = { ...entry, stock_status: "reversal_requested" };
          return { status: 200, body: { data: ticket } };
        },
      }),
    );

    const see = page.getByRole("link", { name: "Ver o que acontece se desfizer" });
    await expect(see).toBeVisible();
    await expectAccessible(page);
    await see.press("Enter");
    await expect(page.getByRole("heading", { level: 1, name: "Desfazer a entrada do ticket 48213" })).toBeVisible();

    const accept = page.getByRole("button", { name: "Aceitar" });
    await expect(accept).toBeEnabled();
    await accept.press("Enter");
    const reason = page.getByRole("textbox", { name: "Motivo" });
    await expect(reason).toBeFocused();
    await expectAccessible(page);
    await reason.pressSequentially("Peso errado");
    await accept.press("Enter");

    await expect(
      page.getByRole("heading", { level: 2, name: "Situação no estoque: Desfazendo no estoque" }),
    ).toBeVisible();
    expect(calls).toEqual([{ preview_token: "token-1" }, { reason: "Peso errado" }]);
  });
});
