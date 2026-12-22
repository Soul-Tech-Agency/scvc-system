import { expect, test, type Page } from "@playwright/test";

import { errorBody, pageOf } from "@/test/factories";

import {
  CASH_ID,
  MONTH,
  aCashAccount,
  aClosedAccount,
  aMonthDetail,
} from "@/features/finance/period-close/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

type MonthDetail = ReturnType<typeof aMonthDetail>;

const PATH = `/financeiro/fechamento/${MONTH}`;

function reopenedMonth(): MonthDetail {
  return aMonthDetail({
    state: "reopened",
    accounts: [aClosedAccount(), aCashAccount({ state: "closed", last_closed_month: MONTH })],
  });
}

function closedMonth(): MonthDetail {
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

test.describe("Fechamento: Fechar mês and Reabrir mês (#129 deploy 2)", () => {
  test("closes a month reopened alone and reads it again when the answer has no data", async ({ page }) => {
    let detail = reopenedMonth();
    let reads = 0;
    await open(page, {
      [`GET /period-closes/months/${MONTH}`]: () => {
        reads += 1;
        return { status: 200, body: { data: detail } };
      },
      [`POST /period-closes/months/${MONTH}/close`]: () => {
        detail = closedMonth();
        return { status: 200, body: { data: null } };
      },
    });

    await page.getByRole("button", { name: "Fechar mês" }).click();
    const dialog = page.getByRole("alertdialog");
    await expect(dialog).toContainText("Fechar o mês de julho de 2026?");
    const readsBefore = reads;
    await dialog.getByRole("button", { name: "Fechar mês" }).click();

    await expect(page.getByText("Mês fechado.").first()).toBeVisible();
    await expect(page.getByRole("button", { name: "Reabrir mês" })).toBeVisible();
    expect(reads).toBeGreaterThan(readsBefore);
  });

  test("lists and links the open accounts when the close is refused", async ({ page }) => {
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

    await page.getByRole("button", { name: "Fechar mês" }).click();
    const dialog = page.getByRole("alertdialog");
    await dialog.getByRole("button", { name: "Fechar mês" }).click();

    await expect(dialog.getByRole("alert")).toContainText("Ainda há contas abertas neste mês.");
    await expect(dialog.getByRole("link", { name: "Caixa da balança" })).toHaveAttribute(
      "href",
      `/financeiro/fechamento/${MONTH}/${CASH_ID}`,
    );
  });

  test("reopens a closed month with a reason", async ({ page }) => {
    let detail = closedMonth();
    const bodies: unknown[] = [];
    await open(page, {
      [`GET /period-closes/months/${MONTH}`]: () => ({ status: 200, body: { data: detail } }),
      [`POST /period-closes/months/${MONTH}/reopen`]: (request) => {
        bodies.push(request.postDataJSON());
        detail = reopenedMonth();
        return { status: 200, body: { data: detail } };
      },
    });

    await page.getByRole("button", { name: "Reabrir mês" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByLabel("Motivo").fill("Nota atrasada de julho.");
    await dialog.getByRole("button", { name: "Reabrir mês" }).click();

    await expect(page.getByText("Mês reaberto.").first()).toBeVisible();
    await expect(page.getByRole("button", { name: "Fechar mês" })).toBeVisible();
    expect(bodies).toEqual([{ reason: "Nota atrasada de julho." }]);
  });
});
