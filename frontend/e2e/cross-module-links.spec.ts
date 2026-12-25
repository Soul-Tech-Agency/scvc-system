import { expect, test, type Page } from "@playwright/test";

import { aCategory, aFreight, anAccount } from "@/features/finance/test/factories";
import { aCompany, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany } from "./support/mock-api";
import { clerk, posted, weighing } from "./weighing-mock";

const merchant = aCompany({ id: "x1", name: "Cerealista Dona", kind: "grain_merchant" });

function withFinance() {
  return {
    ...weighing(),
    ...signedIn({ companies: [merchant, clerk] }),
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory({ name: "Frete" })]) }),
    "GET /freights": () => ({ status: 200, body: pageOf([aFreight()], 20) }),
    "GET /titles": () => ({ status: 200, body: pageOf([], 20) }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
  };
}

function company(id: string, permissions: string[]) {
  return aCompany({
    id,
    name: "Cerealista Restrita",
    membership: { member_id: `m-${id}`, role: "restricted", permissions, effective_permissions: permissions },
  });
}

async function openTicketMenu(page: Page) {
  await page.getByRole("button", { name: "Mais ações" }).first().click();
}

test.describe("ticket to freight, across weighing and finance", () => {
  test("carries the ticket from its page to the freight form", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, merchant.id);
    await mockApi(page, withFinance());
    await page.goto(`/balanca/tickets/${posted.id}`);
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1 })).toContainText(posted.scale_code);

    await openTicketMenu(page);
    const register = page.getByRole("menuitem", { name: "Registrar frete" });
    await expect(register).toHaveAttribute("href", `/financeiro/fretes/novo?ticket=${posted.id}`);
    await expect(page.getByRole("menuitem", { name: "Ver fretes do ticket" })).toHaveAttribute(
      "href",
      `/financeiro/fretes?ticket=${posted.id}`,
    );
    await register.click();

    await expect(page).toHaveURL(new RegExp(`/financeiro/fretes/novo\\?ticket=${posted.id}$`));
    await expect(page.getByRole("heading", { level: 1, name: "Registrar frete" })).toBeVisible();
    await expect(page.getByText(new RegExp(`Ticket ${posted.scale_code}`)).first()).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Código do ticket" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("lists the freights of the ticket from the ticket page", async ({ page }) => {
    await storeActiveCompany(page, merchant.id);
    const calls = await mockApi(page, withFinance());
    await page.goto(`/balanca/tickets/${posted.id}`);
    await waitForHydration(page);

    await openTicketMenu(page);
    await page.getByRole("menuitem", { name: "Ver fretes do ticket" }).click();

    await expect(page).toHaveURL(new RegExp(`/financeiro/fretes\\?ticket=${posted.id}$`));
    await expect(page.getByRole("heading", { level: 1, name: "Fretes" })).toBeVisible();
    await expect.poll(() => calls.some((call) => call.startsWith("GET /freights"))).toBe(true);
  });

  test("offers only the freight links the permissions allow", async ({ page }) => {
    const readOnly = company("x2", ["ticket:read", "freight:read"]);
    await storeActiveCompany(page, readOnly.id);
    await mockApi(page, { ...withFinance(), ...signedIn({ companies: [readOnly] }) });
    await page.goto(`/balanca/tickets/${posted.id}`);
    await waitForHydration(page);

    await openTicketMenu(page);
    await expect(page.getByRole("menuitem", { name: "Ver fretes do ticket" })).toBeVisible();
    await expect(page.getByRole("menuitem", { name: "Registrar frete" })).toHaveCount(0);
  });

  test("offers no freight link to someone who can only read tickets", async ({ page }) => {
    const ticketsOnly = company("x3", ["ticket:read"]);
    await storeActiveCompany(page, ticketsOnly.id);
    await mockApi(page, { ...withFinance(), ...signedIn({ companies: [ticketsOnly] }) });
    await page.goto(`/balanca/tickets/${posted.id}`);
    await waitForHydration(page);

    await expect(page.getByRole("heading", { level: 1 })).toContainText(posted.scale_code);
    const menu = page.getByRole("button", { name: "Mais ações" });
    if ((await menu.count()) > 0) {
      await menu.first().click();
      await expect(page.getByRole("menuitem", { name: "Registrar frete" })).toHaveCount(0);
      await expect(page.getByRole("menuitem", { name: "Ver fretes do ticket" })).toHaveCount(0);
    }
  });
});
