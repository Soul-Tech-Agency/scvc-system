import { expect, test, type Locator, type Page } from "@playwright/test";

import { aSettlement, aTitle, anAccount, anInstallment } from "@/features/finance/test/factories";

import { SHORT, TITLE_ID, open, pageOf } from "./finance-commerce-world";

const POINTERS = [
  { name: "click", hasTouch: false, press: (field: Locator) => field.click() },
  { name: "click before the text", hasTouch: false, press: (field: Locator) => field.click({ position: { x: 4, y: 12 } }) },
  { name: "tap", hasTouch: true, press: (field: Locator) => field.tap() },
];

type Sent = { body: Record<string, unknown> | null };

const owed = aTitle({
  id: TITLE_ID,
  amount: 1_098_000,
  open_amount: 1_098_000,
  installments: [anInstallment({ amount: 1_098_000, open: 1_098_000 })],
});

async function openSettlement(page: Page): Promise<Sent> {
  const sent: Sent = { body: null };
  await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, SHORT, {
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /titles/*": () => ({ status: 200, body: { data: owed } }),
    "POST /settlements": (request) => {
      sent.body = request.postDataJSON();
      return { status: 201, body: { data: aSettlement() } };
    },
  });
  await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
  return sent;
}

for (const { name, hasTouch, press } of POINTERS) {
  test.describe(`A filled amount, after a ${name}`, () => {
    test.use({ hasTouch });

    test("the zeros of juros and desconto are replaced by what is typed", async ({ page }) => {
      const sent = await openSettlement(page);
      const dialog = page.getByRole("dialog");
      await dialog.getByRole("button", { name: /Juros, multa ou desconto/ }).click();
      const interest = dialog.getByRole("textbox", { name: "Juros e multa" });
      const discount = dialog.getByRole("textbox", { name: "Desconto" });

      await press(interest);
      await page.keyboard.type("20,00");
      await expect(interest).toHaveValue("20,00");
      await press(discount);
      await press(discount);
      await page.keyboard.type("5,00");
      await expect(discount).toHaveValue("5,00");
      await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();

      await expect(page.getByText("Baixa registrada.")).toBeVisible();
      expect(sent.body).toMatchObject({ amount: 1_098_000, interest: 2_000, discount: 500 });
    });
  });
}
