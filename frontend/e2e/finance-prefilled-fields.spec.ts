import { expect, test, type Locator, type Page } from "@playwright/test";

import { NEXT_SALE_NUMBER, openBrokerage } from "./finance-brokerage-world";
import { SHORT, open } from "./finance-commerce-world";
import { BASE, openService, serviceState } from "./finance-service-contracts-world";

const FORMS = [
  {
    name: "a sale contract",
    suggested: NEXT_SALE_NUMBER,
    openForm: async (page: Page) => {
      await openBrokerage(page, "/comercial/contratos/novo", SHORT);
      await page.getByRole("radio", { name: "Venda" }).check();
    },
  },
  {
    name: "a service contract",
    suggested: "002/2026",
    openForm: async (page: Page) => {
      await openService(page, `${BASE}/novo`, serviceState());
    },
  },
  {
    name: "a partner contract",
    suggested: "004/2026",
    openForm: async (page: Page) => {
      await open(page, "/comercial/contratos-de-socios/novo", SHORT, {
        "GET /partner-contracts/next-number": () => ({ status: 200, body: { data: { number: "004/2026" } } }),
        "GET /partner-contracts/eligible-sellers": () => ({
          status: 200,
          body: { data: [{ partner_id: "01960000-0000-7000-8000-0000000009e1", name: "Sócio A" }] },
        }),
      });
    },
  },
];

const POINTERS = [
  { name: "click", hasTouch: false, press: (field: Locator) => field.click() },
  { name: "click on the text", hasTouch: false, press: (field: Locator) => field.click({ position: { x: 30, y: 12 } }) },
  { name: "tap", hasTouch: true, press: (field: Locator) => field.tap() },
];

for (const { name, hasTouch, press } of POINTERS) {
  test.describe(`A field the system filled, after a ${name}`, () => {
    test.use({ hasTouch });

    for (const form of FORMS) {
      test(`the typed number replaces the suggested one of ${form.name}`, async ({ page }) => {
        await form.openForm(page);
        const field = page.getByRole("textbox", { name: /Número do contrato/ });
        await expect(field).toHaveValue(form.suggested);
        await press(field);
        await page.keyboard.type("CT-7781");
        await expect(field).toHaveValue("CT-7781");
      });
    }
  });
}
