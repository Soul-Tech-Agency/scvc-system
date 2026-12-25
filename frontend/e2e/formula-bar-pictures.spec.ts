import { expect, test, type Page } from "@playwright/test";

import { aValue } from "@/features/dashboard/test/dashboard-factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi } from "./support/mock-api";

const bar = (page: Page) => page.getByRole("textbox", { name: "Conta" });
const formula = async (page: Page) => JSON.parse((await page.getByTestId("formula").textContent()) ?? "null");
const current = (page: Page) => page.locator("strong");
const type = (page: Page, text: string) => page.keyboard.type(text, { delay: 15 });
const n = (value: string) => ({ const: value });
const BALANCE = { metric: "finance.account_balance" };

async function open(page: Page, name = "vazia", { loading = false } = {}) {
  await mockApi(page, {
    "POST /dashboard/preview": async () => {
      if (loading) await new Promise((resolve) => setTimeout(resolve, 60_000));
      return { status: 200, body: { data: aValue() } };
    },
  });
  await page.goto(`/exemplo-conta?caso=${name}`);
  await waitForHydration(page);
  await expect(bar(page)).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

async function toEnd(page: Page) {
  await bar(page).focus();
  await page.keyboard.press("ControlOrMeta+End");
}

function layoutProblems(page: Page) {
  return page.evaluate(() => {
    const found: string[] = [];
    const field = document.querySelector("[role=textbox][aria-haspopup]")!.parentElement!.parentElement!.getBoundingClientRect();
    const list = document.querySelector("[role=listbox]")?.parentElement?.getBoundingClientRect();
    if (list) {
      if (list.top < field.bottom) found.push(`list over the field: ${list.top} < ${field.bottom}`);
      if (list.left < 0 || list.right > document.documentElement.clientWidth) found.push("list outside the screen");
      for (const error of document.querySelectorAll("[role=alert]")) {
        const box = error.getBoundingClientRect();
        if (box.height > 0 && box.bottom > list.top + 1 && box.top < list.bottom) found.push("list over the error");
      }
    }
    for (const element of document.querySelectorAll<HTMLElement>("main *")) {
      if (element.closest(".sr-only") || getComputedStyle(element).textOverflow === "ellipsis" || element.closest("[role=combobox]") || element.scrollWidth <= element.clientWidth + 1) continue;
      if (getComputedStyle(element).display !== "inline") found.push(`too wide: ${element.tagName} ${element.textContent?.slice(0, 30)}`);
    }
    return found;
  });
}

const STATES: [string, string, (page: Page) => Promise<void>, { loading?: boolean }?][] = [
  ["1-empty", "vazia", async (page) => bar(page).focus()],
  ["2-suggestions", "vazia", async (page) => { await toEnd(page); await type(page, "m"); }],
  ["2b-all-suggestions", "vazia", async (page) => { await toEnd(page); await page.getByRole("button", { name: "Número", exact: true }).click(); }],
  ["3-function", "vazia", async (page) => { await toEnd(page); await type(page, "se(5>3;1"); await page.waitForTimeout(900); }],
  ["4-error-in-long", "longa", async (page) => {
    await toEnd(page);
    await page.keyboard.press("ControlOrMeta+Home");
    for (let step = 0; step < 10; step += 1) await page.keyboard.press("ArrowRight");
    await type(page, "*/");
    await expect(page.locator("[data-formula-error]").first()).toBeVisible();
  }],
  ["4b-error-with-list", "longa", async (page) => {
    await toEnd(page);
    await type(page, "+");
    await page.getByRole("button", { name: "Salvar" }).click();
    await page.getByRole("button", { name: "Número", exact: true }).click();
    await expect(page.locator("[role=alert]").filter({ hasText: "Falta" })).toBeVisible();
  }],
  ["5-long", "longa", async () => {}],
  ["6-longest-names", "nomes", async (page) => {
    await toEnd(page);
    await page.getByRole("button", { name: "Filtros" }).click();
  }],
  ["7-hidden-name", "oculto", async () => {}],
  ["8-loading", "longa", async () => {}, { loading: true }],
  ["a-cards", "cards", async () => {}],
  ["b-cards-list", "vazia_cards", async (page) => { await toEnd(page); await type(page, "card"); }],
  ["c-circle", "cards", async (page) => {
    await toEnd(page);
    await type(page, "+[Card: Usa este]");
    await expect(page.getByText("Este card já depende de Usa este.")).toBeVisible();
  }],
  ["d-removed-card", "removido", async () => {}],
  ["e-remove-dialog", "cards", async (page) => {
    await page.getByRole("button", { name: "Remover card" }).click();
    await expect(page.getByRole("alertdialog")).toContainText("3 contas usam este card");
  }],
];

test.describe("pictures @pictures", () => {
  for (const colorScheme of ["light", "dark"] as const) {
    for (const [width, zoom] of [[360, 100], [768, 100], [1440, 100], [360, 200], [1440, 200]]) {
      for (const [name, example, prepare, options] of STATES) {
        const file = `${name}-${width}-${colorScheme}${zoom === 100 ? "" : "-200"}`;
        test(file, async ({ page, browserName }) => {
          test.skip(browserName === "webkit" && (colorScheme === "dark" || zoom === 200), "Chromium has them");
          await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
          await page.setViewportSize({ width, height: 900 });
          await open(page, example, options);
          if (zoom !== 100) await page.addStyleTag({ content: `html { font-size: ${zoom}% }` });
          await prepare(page);
          await page.waitForTimeout(700);
          await page.screenshot({ path: `pictures/${browserName}-${file}.png`, fullPage: true, caret: "initial" });
          expect.soft(await layoutProblems(page)).toEqual([]);
          expect.soft(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
          expect.soft(
            (await wcagViolations(page)).filter(
              ({ rule }) => rule !== "scrollable-region-focusable",
            ),
          ).toEqual([]);
          if (name === "7-hidden-name" && width === 1440 && zoom === 100) {
            expect.soft((await bar(page).boundingBox())!.height).toBeLessThan(36);
          }
        });
      }
    }
  }
});

test("keyboard only, from the title to the save button", async ({ page }) => {
  await open(page);
  await page.getByLabel("Título").focus();
  await page.keyboard.press("Tab");
  await expect(bar(page)).toBeFocused();
  await type(page, "se");
  await expect(page.getByRole("option").first()).toHaveText(/^SE /);
  await page.keyboard.press("Enter");
  await expect(bar(page)).toHaveText("=SE(");
  await expect(current(page)).toHaveText("comparação");
  await type(page, "saldo");
  await page.keyboard.press("Enter");
  await type(page, ">1000;1,5");
  await expect(current(page)).toHaveText("valor se sim");
  await type(page, ";");
  await expect(current(page)).toHaveText("valor se não");
  await type(page, "0)");
  await expect(current(page)).toHaveCount(0);
  const wanted = { fn: "if", args: [{ cmp: "gt", args: [BALANCE, n("1000")] }, n("1.5"), n("0")] };
  expect(await formula(page)).toEqual(wanted);

  for (let step = 0; step < "1000;1,5;0)>".length; step += 1) await page.keyboard.press("ArrowLeft");
  await expect(page.getByRole("button", { name: "Filtros" })).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Número", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Filtros" })).toBeFocused();
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("combobox")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("option", { name: /Banco Exemplo/ })).toBeVisible();
  await page.keyboard.type("banco");
  await page.waitForTimeout(300);
  await page.screenshot({ path: `pictures/${test.info().project.name}-9-filter-open.png` });
  await page.keyboard.press("Enter");
  await expect.poll(async () => JSON.stringify(await formula(page))).toContain("account_id");
  await expect(bar(page).getByRole("img")).toHaveAccessibleName(/Banco Exemplo/);

  await bar(page).focus();
  await toEnd(page);
  await type(page, "+");
  await expect(page.getByText("Falta um número depois de +.")).toBeVisible();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Ir para o erro" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(bar(page)).toBeFocused();
  await type(page, "2");
  await expect(page.getByText("Falta um número depois de +.")).toHaveCount(0);
  for (let step = 0; step < 12; step += 1) {
    await page.keyboard.press("Tab");
    if (await page.getByRole("button", { name: "Salvar" }).evaluate((button) => button === document.activeElement)) return;
  }
  throw new Error("the save button was not reached");
});

test("Escape closes only the list, and the arrows go round", async ({ page }) => {
  await open(page);
  await toEnd(page);
  await type(page, "m");
  const options = page.getByRole("option");
  await page.keyboard.press("ArrowUp");
  await expect(options.last()).toHaveAttribute("aria-selected", "true");
  await expect(options.last()).toBeInViewport();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("listbox")).toHaveCount(0);
  await expect(bar(page)).toBeFocused();
  await expect(bar(page)).toHaveText("=m");
});

test("paste, copy, cut, undo and redo", async ({ page }) => {
  await open(page);
  await page.getByLabel("Título").fill("=SOMA([Saldo das contas];1.5)");
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("ControlOrMeta+c");
  await toEnd(page);
  await page.keyboard.press("ControlOrMeta+v");
  await expect(bar(page).getByRole("img", { name: "Saldo das contas" })).toBeVisible();
  await expect(page.getByText("Use vírgula para as casas decimais e não use ponto.")).toBeVisible();
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await page.keyboard.press("Backspace");
  await page.waitForTimeout(700);
  await type(page, ",5)");
  const wanted = { fn: "sum", args: [BALANCE, n("1.5")] };
  expect(await formula(page)).toEqual(wanted);
  await page.waitForTimeout(700);
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("ControlOrMeta+x");
  await expect(bar(page)).toHaveText("");
  await page.keyboard.press("ControlOrMeta+z");
  expect(await formula(page)).toEqual(wanted);
  await page.keyboard.press("ControlOrMeta+Shift+z");
  await expect(bar(page)).toHaveText("");
  await page.keyboard.press("ControlOrMeta+v");
  expect(await formula(page)).toEqual(wanted);
  await page.getByLabel("Título").focus();
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("ControlOrMeta+v");
  await expect(page.getByLabel("Título")).toHaveValue("=SOMA([Saldo das contas];1,5)");
});

test("arrows, Backspace and Delete treat a figure as one piece", async ({ page }) => {
  await open(page, "oculto");
  await toEnd(page);
  await page.keyboard.press("Backspace");
  if ((await bar(page).getByRole("img").count()) === 2) await page.keyboard.press("Backspace");
  await expect(bar(page).getByRole("img")).toHaveCount(1);
  await expect(bar(page)).toHaveText(/-$/);
  await type(page, "2");
  expect(await formula(page)).toMatchObject({ op: "sub", args: [{ metric: "finance.account_balance" }, n("2")] });
});

test("an accent typed with a dead key", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "needs Chromium's input protocol");
  await open(page);
  await toEnd(page);
  const client = await page.context().newCDPSession(page);
  await type(page, "m");
  await client.send("Input.imeSetComposition", { text: "´", selectionStart: 1, selectionEnd: 1 });
  await client.send("Input.insertText", { text: "é" });
  await type(page, "d");
  await expect(bar(page)).toHaveText("=méd");
  await expect(page.getByRole("option").first()).toHaveText(/^MÉDIA/);
  await page.keyboard.press("Enter");
  await type(page, "2;4)");
  expect(await formula(page)).toEqual({ fn: "avg", args: [n("2"), n("4")] });
});

test("a phone keyboard composes a word and corrects it", async ({ page, browserName }) => {
  test.skip(browserName !== "chromium", "needs Chromium's input protocol");
  await open(page);
  await toEnd(page);
  const client = await page.context().newCDPSession(page);
  for (const text of ["m", "me", "med", "medi"]) {
    await client.send("Input.imeSetComposition", { text, selectionStart: text.length, selectionEnd: text.length });
    await page.waitForTimeout(60);
  }
  await expect(page.getByRole("option").first()).toHaveText(/^MÉDIA/);
  await page.getByRole("option").first().click();
  await expect(bar(page)).toHaveText("=MÉDIA(");
  await client.send("Input.insertText", { text: "2;4)" });
  await expect.poll(() => formula(page)).toEqual({ fn: "avg", args: [n("2"), n("4")] });

  await page.keyboard.press("ControlOrMeta+a");
  await client.send("Input.imeSetComposition", { text: "=soma", selectionStart: 5, selectionEnd: 5 });
  await client.send("Input.insertText", { text: "=Soma " });
  await client.send("Input.insertText", { text: "(1;2)" });
  await expect.poll(() => formula(page)).toEqual({ fn: "sum", args: [n("1"), n("2")] });
});

test("autocorrect replaces a word that was already typed", async ({ page }) => {
  await open(page);
  await expect(bar(page)).toHaveAttribute("autocorrect", "off");
  await expect(bar(page)).toHaveAttribute("spellcheck", "false");
  await toEnd(page);
  await type(page, "sima(1;2)");
  await page.evaluate(() => {
    const text = document.querySelector("[role=textbox][aria-haspopup]")!.firstChild!;
    getSelection()!.setBaseAndExtent(text, 1, text, 5);
    document.execCommand("insertText", false, "Soma");
  });
  await expect.poll(() => formula(page)).toEqual({ fn: "sum", args: [n("1"), n("2")] });
});

test("smart punctuation is read right or refused at its place", async ({ page }) => {
  await open(page);
  await toEnd(page);
  for (const [text, tree, message] of [
    ["=5–3", { op: "sub", args: [n("5"), n("3")] }, null],
    ["=5−3", { op: "sub", args: [n("5"), n("3")] }, null],
    ["=5\u00a0+\u00a03", { op: "add", args: [n("5"), n("3")] }, null],
    ["=5—3", null, 'Não conheço "—".'],
    ["=5+“3”", null, 'Não conheço "“".'],
    ["=5. +3", null, "Use vírgula para as casas decimais"],
    ["=(1;2)", null, 'Use ";" só entre as partes de uma função'],
    ["=1>2", null, "Uma comparação só pode ser a primeira parte de SE"],
  ] as const) {
    await page.keyboard.press("ControlOrMeta+a");
    await page.keyboard.insertText(text);
    await expect.poll(() => formula(page), { message: text }).toEqual(tree);
    if (message) await expect(page.locator("[role=alert]").filter({ hasText: message })).toBeVisible();
  }
});

test("with a phone keyboard on the screen, the field and the suggestions are seen", async ({ page, browserName }) => {
  await page.setViewportSize({ width: 360, height: 400 });
  await open(page, "longa");
  await toEnd(page);
  await type(page, "+est");
  await expect(page.getByRole("option").first()).toBeInViewport();
  await page.screenshot({ path: `pictures/${browserName}-9-phone-keyboard-open.png` });
  const caret = await page.evaluate(() => getSelection()!.getRangeAt(0).getBoundingClientRect().top);
  expect(caret).toBeGreaterThanOrEqual(0);
  expect(caret).toBeLessThan(400);
});

test("touch: a tap on a suggestion writes it, and a tap outside closes the list", async ({ browser, browserName }) => {
  const context = await browser.newContext({
    hasTouch: true, isMobile: true, viewport: { width: 390, height: 844 }, deviceScaleFactor: 2, locale: "pt-BR", timezoneId: "America/Sao_Paulo",
    baseURL: test.info().project.use.baseURL,
  });
  const page = await context.newPage();
  await open(page);
  await page.getByRole("button", { name: "Número", exact: true }).tap();
  await expect(page.getByRole("listbox")).toBeVisible();
  const small = await page.getByRole("option").evaluateAll((options) => options.filter((option) => option.getBoundingClientRect().height < 44).length);
  expect(small).toBe(0);
  await page.screenshot({ path: `pictures/${browserName}-9-touch-list.png` });
  await page.getByRole("option", { name: /Saldo das contas/ }).tap();
  await expect.poll(() => formula(page)).toEqual(BALANCE);
  await bar(page).getByRole("img").tap();
  await expect(page.getByRole("button", { name: "Filtros" })).toBeVisible();
  await page.getByRole("button", { name: "Número", exact: true }).tap();
  await page.getByRole("heading", { name: "Exemplo com dados inventados" }).tap();
  await expect(page.getByRole("listbox")).toHaveCount(0);
  await context.close();
});

test("a card is chosen by keyboard, copied, pasted, and never guessed", async ({ page }) => {
  const sent: string[] = [];
  page.on("request", (request) => {
    if (request.method() === "POST" && request.url().endsWith("/dashboard/preview")) sent.push(request.postData() ?? "");
  });
  await open(page, "vazia_cards");
  await toEnd(page);
  await type(page, "folga");
  await expect(page.getByRole("option")).toHaveText([/^Card: Folga \(posição 2\) $/, /^Card: Folga \(posição 3\) R\$/]);
  await page.keyboard.press("Enter");
  await type(page, "/2");
  const half = { op: "div", args: [{ card: "01960000-0000-4000-8000-000000000402" }, n("2")] };
  await expect.poll(() => formula(page)).toEqual(half);
  await expect.poll(() => sent.length).toBeGreaterThan(0);
  expect(JSON.parse(sent.at(-1) ?? "").uses.map((card: { title: string }) => card.title)).toEqual(["Folga"]);

  await page.keyboard.press("ControlOrMeta+a");
  await type(page, "=[Card: Caixa projetado (2026): soma de todas as contas; 50% à vista]*2");
  const twice = { op: "mul", args: [{ card: "01960000-0000-4000-8000-000000000401" }, n("2")] };
  await expect.poll(() => formula(page)).toEqual(twice);
  await page.waitForTimeout(700);
  await page.keyboard.press("ControlOrMeta+a");
  await page.keyboard.press("ControlOrMeta+x");
  await page.keyboard.press("ControlOrMeta+v");
  await expect.poll(() => formula(page)).toEqual(twice);

  await page.keyboard.press("ControlOrMeta+a");
  await type(page, "=[Card: Folga]");
  await expect(page.getByText("Há mais de um card com este título.")).toBeVisible();
  expect(await formula(page)).toBeNull();
});
