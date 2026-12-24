import { expect, test, type Locator, type Page } from "@playwright/test";

import { someSettings } from "@/features/finance/test/factories";

import { NEXT_SALE_NUMBER, openBrokerage } from "./finance-brokerage-world";
import { SHORT, id, open } from "./finance-commerce-world";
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

async function openFee(page: Page) {
  await open(page, `/comercial/retiradas/${id(30)}`, SHORT, {
    "GET /finance/settings": () => ({ status: 200, body: { data: someSettings({ drying_cleaning_fee_per_sack: 80 }) } }),
  });
  await page.getByRole("status").getByRole("button", { name: "Definir taxa" }).click();
}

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

for (const { name, hasTouch, press } of POINTERS) {
  test.describe(`The default fee of a withdrawal, after a ${name}`, () => {
    test.use({ hasTouch });

    test("is replaced by the typed fee", async ({ page }) => {
      await openFee(page);
      const fee = page.getByRole("textbox", { name: "Taxa de secagem e limpeza" });
      await expect(fee).toHaveValue("0,80");
      await press(fee);
      await page.keyboard.type("125");
      await expect(fee).toHaveValue("1,25");
    });
  });
}

test("the default fee of a withdrawal is selected when the dialog opens", async ({ page }) => {
  await openFee(page);
  const fee = page.getByRole("textbox", { name: "Taxa de secagem e limpeza" });
  await expect(fee).toHaveValue("0,80");
  await expect(fee).toBeFocused();
  await page.keyboard.type("1");
  await expect(fee).toHaveValue("0,01");
});
