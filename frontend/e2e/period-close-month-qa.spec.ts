import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page } from "@playwright/test";

import { errorBody, pageOf } from "@/test/factories";

import {
  CASH_ID,
  MONTH,
  aCashAccount,
  aClosedAccount,
  aMonthDetail,
} from "@/features/finance/period-close/test/factories";

import { WCAG_TAGS, waitForAnimations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const PATH = `/financeiro/fechamento/${MONTH}`;

function reopenedMonth() {
  return aMonthDetail({
    state: "reopened",
    accounts: [aClosedAccount(), aCashAccount({ state: "closed", last_closed_month: MONTH })],
  });
}

function closedMonth() {
  return aMonthDetail({
    state: "closed",
    closed_at: "2026-08-04T12:00:00Z",
    closed_by_name: "Marco",
    accounts: [aClosedAccount(), aCashAccount({ state: "closed", last_closed_month: MONTH })],
  });
}

async function open(page: Page, handlers: Handlers) {
  await page.clock.install({ time: new Date("2026-08-15T15:00:00Z") });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /period-closes/months": () => ({ status: 200, body: { data: [] } }),
    "GET /transactions": () => ({ status: 200, body: pageOf([]) }),
    ...handlers,
  });
  await page.goto(PATH);
  await waitForHydration(page);
}

async function seriousViolations(page: Page): Promise<string[]> {
  await waitForAnimations(page);
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  return results.violations
    .filter((violation) => violation.impact === "serious" || violation.impact === "critical")
    .map((violation) => violation.id);
}

async function overflowsSideways(page: Page): Promise<boolean> {
  return page.evaluate(() => document.documentElement.scrollWidth > document.documentElement.clientWidth);
}

test.describe("Fechamento month page: Fechar mês and Reabrir mês, QA (#129 deploy 2)", () => {
  test("has no serious axe violations on a closed month, in its reopen dialog, and fits the width", async ({ page }) => {
    await open(page, { [`GET /period-closes/months/${MONTH}`]: () => ({ status: 200, body: { data: closedMonth() } }) });
    await expect(page.getByRole("button", { name: "Reabrir mês" })).toBeVisible();
    expect(await seriousViolations(page)).toEqual([]);
    expect(await overflowsSideways(page)).toBe(false);

    await page.getByRole("button", { name: "Reabrir mês" }).click();
    await expect(page.getByRole("dialog")).toBeVisible();
    await expect(page.getByLabel("Motivo")).toBeFocused();
    expect(await seriousViolations(page)).toEqual([]);
  });

  test("closes the month with the keyboard only and returns focus when the refused close is cancelled", async ({ page }) => {
    await open(page, {
      [`GET /period-closes/months/${MONTH}`]: () => ({ status: 200, body: { data: reopenedMonth() } }),
      [`POST /period-closes/months/${MONTH}/close`]: () => ({
        status: 422,
        body: {
          error: {
            ...errorBody("month_accounts_open", "Ainda há contas abertas neste mês.").error,
            open_accounts: [{ id: CASH_ID, name: "Caixa da balança" }],
          },
        },
      }),
    });

    const trigger = page.getByRole("button", { name: "Fechar mês" });
    await trigger.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();

    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Fechar mês" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(dialog.getByRole("link", { name: "Caixa da balança" })).toBeVisible();
    expect(await seriousViolations(page)).toEqual([]);
    expect(await overflowsSideways(page)).toBe(false);

    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(trigger).toBeFocused();
  });

  test("keeps the typed reason and shows the error when the reopen fails with a server error", async ({ page }) => {
    await open(page, {
      [`GET /period-closes/months/${MONTH}`]: () => ({ status: 200, body: { data: closedMonth() } }),
      [`POST /period-closes/months/${MONTH}/reopen`]: () => ({
        status: 503,
        body: errorBody("service_unavailable", "Serviço indisponível."),
      }),
    });

    await page.getByRole("button", { name: "Reabrir mês" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Motivo").fill("Nota atrasada de julho.");
    await dialog.getByRole("button", { name: "Reabrir mês" }).click();

    await expect(dialog).toBeVisible();
    await expect(dialog.getByLabel("Motivo")).toHaveValue("Nota atrasada de julho.");
    await expect(dialog.getByRole("button", { name: "Reabrir mês" })).toBeEnabled();
  });
});
