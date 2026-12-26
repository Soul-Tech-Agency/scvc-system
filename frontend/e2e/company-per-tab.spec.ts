import { expect, test, type BrowserContext, type Page } from "@playwright/test";

import { MONTH, aCashAccount, aClosedAccount, aMonthDetail } from "@/features/finance/period-close/test/factories";
import { aCompany, aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, type Handlers } from "./support/mock-api";

const other = aCompany({ id: "c9", name: "Cerealista Rio Claro", document: "11222333000181" });
const MONTH_PATH = `/financeiro/fechamento/${MONTH}`;

type World = { context: BrowserContext; handlers: Handlers; closedIn: (string | undefined)[] };

function world(context: BrowserContext, overrides: Handlers = {}): World {
  const closedIn: (string | undefined)[] = [];
  const detail = aMonthDetail({
    state: "reopened",
    accounts: [aClosedAccount(), aCashAccount({ state: "closed", last_closed_month: MONTH })],
  });
  return {
    context,
    closedIn,
    handlers: {
      ...signedIn({ companies: [owner, other] }),
      "GET /period-closes/months": () => ({ status: 200, body: { data: [] } }),
      "GET /transactions": () => ({ status: 200, body: pageOf([]) }),
      [`GET /period-closes/months/${MONTH}`]: () => ({ status: 200, body: { data: detail } }),
      [`POST /period-closes/months/${MONTH}/close`]: (request) => {
        closedIn.push(request.headers()["x-company-id"]);
        return { status: 200, body: { data: null } };
      },
      ...overrides,
    },
  };
}

async function openTab({ context, handlers }: World, path: string): Promise<Page> {
  const page = await context.newPage();
  await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
  return page;
}

const switcher = (page: Page, name: string) => page.locator("header").getByRole("button", { name: new RegExp(name) });

async function firstTab(tabs: World): Promise<Page> {
  const page = await openTab(tabs, `/companhias?retorno=${encodeURIComponent(MONTH_PATH)}`);
  await page.getByRole("button", { name: new RegExp(`Abrir ${owner.name}`) }).click();
  await expect(page).toHaveURL(new RegExp(`${MONTH_PATH}$`));
  await expect(switcher(page, owner.name)).toBeVisible();
  return page;
}

async function secondTabOnTheOther(tabs: World): Promise<Page> {
  const page = await openTab(tabs, "/companhia");
  await switcher(page, owner.name).click();
  await page.getByRole("button", { name: new RegExp(`^${other.name}`) }).click();
  await expect(switcher(page, other.name)).toBeVisible();
  return page;
}

test.describe("The company of each tab", () => {
  test("closes the month in the company shown after another tab changed the company, also after a reload", async ({
    context,
  }) => {
    const tabs = world(context);
    const first = await firstTab(tabs);
    await secondTabOnTheOther(tabs);

    await expect(switcher(first, owner.name)).toBeVisible();
    await first.getByRole("button", { name: "Fechar mês" }).click();
    await first.getByRole("alertdialog").getByRole("button", { name: "Fechar mês" }).click();
    await expect.poll(() => tabs.closedIn).toEqual([owner.id]);

    await first.reload();
    await expect(switcher(first, owner.name)).toBeVisible();
    expect(await wcagViolations(first)).toEqual([]);
  });

  test("opens a new tab on the company of the tab the person is using", async ({ context }) => {
    const tabs = world(context);
    const first = await firstTab(tabs);
    await secondTabOnTheOther(tabs);

    await first.evaluate(() => window.dispatchEvent(new Event("focus")));
    const third = await openTab(tabs, "/companhia");

    await expect(switcher(third, owner.name)).toBeVisible();
  });

  test("leaves every tab when one signs out", async ({ context }) => {
    const tabs = world(context);
    const first = await firstTab(tabs);
    const second = await secondTabOnTheOther(tabs);

    await second.locator("header").getByRole("button", { name: "Lauro" }).click();
    await second.getByRole("menuitem", { name: "Sair" }).click();

    await expect(second).toHaveURL(/\/entrar/);
    await expect(first).toHaveURL(/\/entrar/);
    expect(await first.evaluate(() => window.sessionStorage.getItem("active_company_id"))).toBeNull();
  });

  test("shows the new user in the first tab when another person signs in in the second", async ({ context }) => {
    let user = aUser();
    const tabs = world(context, { "GET /me": () => ({ status: 200, body: { data: user } }) });
    const first = await firstTab(tabs);
    await expect(first.locator("header").getByRole("button", { name: "Lauro" })).toBeVisible();

    user = aUser({ id: "01960000-0000-7000-8000-0000000000b2", name: "Mariana Souza" });
    await openTab(tabs, "/companhia");

    await expect(first.locator("header").getByRole("button", { name: "Mariana" })).toBeVisible();
    await expect(first.locator("header").getByRole("button", { name: "Lauro" })).toHaveCount(0);
  });
});
