import { expect, test, type Locator, type Page } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { mockApi, signedOut } from "./support/mock-api";

const caretOf = (box: Locator) => box.evaluate((element: HTMLInputElement) => element.selectionStart);

async function openSignIn(page: Page): Promise<{ box: Locator; sent: unknown[] }> {
  const sent: unknown[] = [];
  await mockApi(page, {
    ...signedOut,
    "POST /auth/codes": (request) => {
      sent.push(request.postDataJSON());
      return { status: 202, body: { data: { status: "accepted" } } };
    },
  });
  await page.goto("/entrar");
  await waitForHydration(page);
  return { box: page.getByRole("textbox", { name: "E-mail ou celular" }), sent };
}

test.describe("E-mail ou celular, typed with a real keyboard", () => {
  for (const email of ["2bros@Fazenda.com.br", "1.financeiro@fazenda.com.br", "2022.12@fazenda.com.br", "9-lives@fazenda.com.br"]) {
    test(`sends the e-mail ${email} as typed, in lowercase`, async ({ page }) => {
      const { box, sent } = await openSignIn(page);

      await box.click();
      await page.keyboard.type(email);
      await expect(box).toHaveValue(email);
      await page.keyboard.press("Enter");

      await expect(page).toHaveURL(/\/confirmar$/);
      expect(sent).toEqual([{ contact: email.toLowerCase() }]);
    });
  }

  test("masks a phone while it is typed and sends +55 with the digits", async ({ page }) => {
    const { box, sent } = await openSignIn(page);

    await box.click();
    await page.keyboard.type("14999991111");
    await expect(box).toHaveValue("(14) 99999-1111");
    await expect(page.getByText("O código será enviado por WhatsApp.")).toBeVisible();
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/\/confirmar$/);
    expect(sent).toEqual([{ contact: "+5514999991111" }]);
  });

  test("reads a phone inserted with the country code", async ({ page }) => {
    const { box } = await openSignIn(page);

    await box.click();
    await page.keyboard.insertText("+55 14 99999-1111");

    await expect(box).toHaveValue("(14) 99999-1111");
  });

  test("inserts a digit in the middle of a phone and keeps the caret after it", async ({ page }) => {
    const { box } = await openSignIn(page);
    await box.click();
    await page.keyboard.type("1499991111");
    await expect(box).toHaveValue("(14) 9999-1111");

    for (let step = 0; step < 8; step += 1) await page.keyboard.press("ArrowLeft");
    await page.keyboard.type("7");

    await expect(box).toHaveValue("(14) 97999-1111");
    expect(await caretOf(box)).toBe(7);
  });

  test("removes the digit before the caret on Backspace in the middle of a phone", async ({ page }) => {
    const { box } = await openSignIn(page);
    await box.click();
    await page.keyboard.type("14999991111");

    for (let step = 0; step < 5; step += 1) await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("Backspace");

    await expect(box).toHaveValue("(14) 9999-1111");
    expect(await caretOf(box)).toBeLessThan(10);
  });

  for (const [place, lefts] of [
    ["the dash", 4],
    ["the space", 10],
    ["the closing parenthesis", 11],
  ] as const) {
    test(`keeps the caret where it was when Backspace is pressed right after ${place}`, async ({ page }) => {
      const { box } = await openSignIn(page);
      await box.click();
      await page.keyboard.type("14999991111");
      for (let step = 0; step < lefts; step += 1) await page.keyboard.press("ArrowLeft");
      const before = await caretOf(box);

      await page.keyboard.press("Backspace");

      await expect(box).toHaveValue("(14) 99999-1111");
      expect(await caretOf(box)).toBeLessThanOrEqual(before ?? 0);
    });
  }

  test("empties a phone with Backspace and then takes an e-mail", async ({ page }) => {
    const { box } = await openSignIn(page);
    await box.click();
    await page.keyboard.type("14999991111");

    for (let press = 0; press < 11; press += 1) await page.keyboard.press("Backspace");
    await expect(box).toHaveValue("");
    await page.keyboard.type("ana@fazenda.com.br");

    await expect(box).toHaveValue("ana@fazenda.com.br");
    await expect(page.getByText("O código será enviado por e-mail.")).toBeVisible();
  });

  test("keeps the helper text and the keyboard type while a phone is typed", async ({ page }) => {
    const { box } = await openSignIn(page);

    await expect(box).toHaveAttribute("inputmode", "email");
    await box.click();
    await page.keyboard.type("1499");
    await expect(box).toHaveAttribute("inputmode", "email");
    await expect(box).toHaveAccessibleDescription("O código será enviado por WhatsApp.");
  });

  test("keeps the caret and the number when Backspace or Delete touches the opening parenthesis", async ({ page }) => {
    const { box } = await openSignIn(page);
    await box.click();
    await page.keyboard.type("14999991111");
    for (let step = 0; step < 14; step += 1) await page.keyboard.press("ArrowLeft");
    expect(await caretOf(box)).toBe(1);

    await page.keyboard.press("Backspace");
    await expect(box).toHaveValue("(14) 99999-1111");
    expect(await caretOf(box)).toBeLessThanOrEqual(1);

    await page.keyboard.press("Delete");
    await expect(box).toHaveValue(/^\(\d{2}\) \d{4,5}-\d{4}$/);
  });

  test("goes on typing in place after Backspace over a mask character, with no corruption", async ({ page }) => {
    const { box } = await openSignIn(page);
    await box.click();
    await page.keyboard.type("1499991111");
    for (let step = 0; step < 5; step += 1) await page.keyboard.press("ArrowLeft");
    await page.keyboard.press("Backspace");
    await page.keyboard.type("7");

    await expect(box).toHaveValue(/^\(\d{2}\) \d{4,5}-\d{4}$/);
    expect((await box.inputValue()).replace(/\D/g, "")).toHaveLength(10);
  });

  test("says nothing about e-mail or WhatsApp for letters without an @, and asks for a phone on submit", { tag: "@visual" }, async ({ page }) => {
    const { box, sent } = await openSignIn(page);
    await box.click();
    await page.keyboard.type("ana");

    await expect(page.getByText("O código será enviado por e-mail.")).toHaveCount(0);
    await expect(page.getByText("O código será enviado por WhatsApp.")).toHaveCount(0);
    await page.keyboard.press("Enter");

    await expect(box).toHaveAccessibleDescription("Confira o celular. Exemplo: (14) 99999-9999.");
    expect(await wcagViolations(page)).toEqual([]);
    expect(sent).toEqual([]);
  });

  for (const [typed, message] of [
    ["ana@", "Confira o e-mail. Exemplo: nome@empresa.com.br."],
    ["1499", "Informe o celular com DDD. Exemplo: (14) 99999-9999."],
    ["0499999999", "Confira o celular. Exemplo: (14) 99999-9999."],
  ] as const) {
    test(`tells ${typed} with the right words, with no WCAG violation`, { tag: "@visual" }, async ({ page }) => {
      const { box, sent } = await openSignIn(page);
      await box.click();
      await page.keyboard.type(typed);

      await page.keyboard.press("Enter");

      await expect(box).toHaveAccessibleDescription(message);
      await expect(box).toBeFocused();
      expect(await wcagViolations(page)).toEqual([]);
      expect(sent).toEqual([]);
    });
  }
});
