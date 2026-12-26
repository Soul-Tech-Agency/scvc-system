import { expect, test, type Locator, type Page } from "@playwright/test";

import type { Formula, LayoutCard } from "@/features/dashboard/api/types";
import {
  aCard,
  aCatalog,
  aValue,
  anUnsupportedCard,
  BALANCE,
  cardId,
  IDS,
  PAYABLE,
  RECEIVABLE,
} from "@/features/dashboard/test/dashboard-factories";

import { wcagViolations } from "./support/axe";
import { pressBack } from "./support/back";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const NOTHING = { value: null, unit: null };
const LONG = "Total a receber menos tudo o que falta pagar, com título longo";
const CORN_STOCK: Formula = { metric: "inventory.stock", params: { product_id: IDS.corn, harvest: "current" } };
const LONG_FORMULA: Formula = {
  op: "sub",
  args: [{ op: "add", args: [BALANCE, RECEIVABLE, BALANCE, RECEIVABLE] }, { op: "add", args: [PAYABLE, PAYABLE] }],
};
const HARVESTS = Array.from({ length: 8 }, (_, index) => ({
  id: `01960000-0000-7000-8000-0000000005${String(index).padStart(2, "0")}`,
  name: `Milho safra ${index + 1} de 2026/27`,
  crop: "milho",
}));

const CARDS: LayoutCard[] = [
  aCard(1, { title: "Saldo das contas" }),
  aCard(2, { title: LONG, formula: LONG_FORMULA }),
  aCard(3, { title: "Estoque · Milho", formula: CORN_STOCK }),
  aCard(4, { title: "Preço da soja", width: 2 }),
  aCard(5, { title: "Cálculo com falha" }),
  aCard(6, { title: "Dado reservado", width: 3 }),
  anUnsupportedCard(7),
  aCard(8, { title: "Relação", formula: { op: "div", args: [BALANCE, RECEIVABLE] } }),
];
const PLACED: LayoutCard[] = [
  aCard(1, { title: "Saldo das contas", grid: { x: 9, y: 0, w: 3, h: 2 } }),
  aCard(2, { title: LONG, formula: LONG_FORMULA, grid: { x: 0, y: 0, w: 3, h: 2 } }),
  aCard(3, { title: "Estoque · Milho", formula: CORN_STOCK, grid: { x: 3, y: 0, w: 6, h: 6 } }),
  aCard(4, { title: "Preço da soja", grid: { x: 0, y: 2, w: 3, h: 2 } }),
  aCard(5, { title: "Cálculo com falha", grid: { x: 9, y: 3, w: 3, h: 2 } }),
  aCard(6, { title: "Dado reservado", grid: { x: 0, y: 4, w: 3, h: 2 } }),
  { ...anUnsupportedCard(7), grid: { x: 0, y: 6, w: 12, h: 1 } },
  aCard(8, { title: "Relação" }),
];

const VALUES = [
  aValue({ id: cardId(1), value: "-90071992547409.90" }),
  aValue({ id: cardId(2), value: "-9876543210.99", unit: "none", warnings: [{ code: "mixed_units", units: ["brl", "sc"] }] }),
  aValue({
    ...NOTHING,
    id: cardId(3),
    harvests: HARVESTS,
    lines: HARVESTS.map((harvest) => ({ harvest, value: "123456789.00", unit: "sc" as const })),
  }),
  aValue({ ...NOTHING, id: cardId(4), state: "unavailable", reason: { code: "not_served" } }),
  aValue({ ...NOTHING, id: cardId(5), state: "failed" }),
  aValue({ ...NOTHING, id: cardId(6), state: "no_permission" }),
  aValue({ ...NOTHING, id: cardId(8), state: "division_by_zero" }),
];

async function open(
  page: Page,
  cards: LayoutCard[],
  held: Promise<void> = Promise.resolve(),
  values = VALUES,
): Promise<string[]> {
  const calls = await mockApi(page, {
    ...signedIn({ companies: [owner] }),
    "GET /dashboard": () => ({ status: 200, body: { data: { version: 1, cards } } }),
    "GET /dashboard/values": async () => {
      await held;
      return {
        status: 200,
        body: { data: { version: 1, evaluated_at: "2026-12-24T17:32:00Z", cards: values } },
      };
    },
    "GET /dashboard/catalog": () => ({ status: 200, body: { data: aCatalog() } }),
    "POST /dashboard/preview": () => ({ status: 200, body: { data: aValue({ value: "1234.50" }) } }),
  });
  await storeActiveCompany(page, owner.id);
  await page.goto("/painel");
  await waitForHydration(page);
  return calls;
}

function readCards(page: Page) {
  return page.locator("section[data-narrow]").evaluateAll((sections) =>
    sections.map((section) => {
      const { left, top, right, bottom } = section.getBoundingClientRect();
      const cutItems = [...section.querySelectorAll<HTMLElement>("[data-card-item]")].map((item) => {
        const region = item.closest("[data-card-content]")!.getBoundingClientRect();
        const box = item.getBoundingClientRect();
        const isInside = box.right <= region.right + 1 && box.bottom <= region.bottom + 1;
        return { isInside, isOutside: region.height < 1 || box.left >= region.right - 1, isWide: item.scrollWidth > item.clientWidth + 1 };
      });
      const lineCut = [...section.querySelectorAll<HTMLElement>("[data-card-clamp]")].some(
        (text) => text.scrollHeight > text.clientHeight + 1,
      );
      return {
        title: section.querySelector("h3")?.textContent ?? "",
        left: Math.round(left),
        top: Math.round(top),
        right: Math.round(right),
        bottom: Math.round(bottom),
        halfShown: cutItems.filter((item) => !item.isInside && !item.isOutside).length,
        tooWide: cutItems.filter((item) => item.isWide).length,
        numbers: [...section.querySelectorAll<HTMLElement>("p[data-card-needs]")].map((number) => {
          const text = number.querySelector("[aria-hidden]")?.textContent ?? number.textContent;
          return {
            size: Number.parseFloat(getComputedStyle(number).fontSize),
            fits: number.clientWidth / (text.length * 0.62),
            isCut: number.scrollWidth > number.clientWidth + 1,
          };
        }),
        smallest: Math.min(
          ...[...section.querySelectorAll("p, li span")].map((text) => Number.parseFloat(getComputedStyle(text).fontSize)),
        ),
        hides: lineCut || section.querySelector("[data-card-needs] [aria-hidden]") !== null || cutItems.some((item) => item.isOutside),
        offersAll: [...section.querySelectorAll("button")].some((button) => button.textContent === "Ver tudo"),
      };
    }),
  );
}

type Seen = Awaited<ReturnType<typeof readCards>>;

function asSeen(cards: Seen): Seen {
  return [...cards].sort((a, b) => a.top - b.top || a.left - b.left);
}

function expectSound(cards: Seen, width: number, scale = 1) {
  cards.forEach((card, index) => {
    expect(card.halfShown, `${card.title}: a line shown by half`).toBe(0);
    expect(card.tooWide, `${card.title}: a text wider than the card`).toBe(0);
    expect(card.offersAll, `${card.title}: what is hidden is announced`).toBe(card.hides);
    for (const { size, fits: room, isCut } of card.numbers) {
      const fits = Math.max(12, Math.min(30 * scale, room));
      expect(isCut, `${card.title}: a number cut`).toBe(false);
      expect(Math.abs(size - fits), `${card.title}: a number of ${size} px where ${fits} fits`).toBeLessThan(1);
    }
    expect(card.smallest, `${card.title}: a text too small`).toBeGreaterThanOrEqual(12);
    if (width < 1024) expect(card.hides, `${card.title}: nothing hidden`).toBe(false);
    for (const other of cards.slice(index + 1)) {
      const overlap =
        card.left < other.right && other.left < card.right && card.top < other.bottom && other.top < card.bottom;
      expect(overlap, `${card.title} over ${other.title}`).toBe(false);
    }
  });
  expect(cards.map((card) => card.title)).toEqual(asSeen(cards).map((card) => card.title));
}

test.describe("the dashboard's grid (G3a)", () => {
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width and colors");

  for (const colorScheme of ["light", "dark"] as const) {
    for (const width of [360, 768, 1024, 1440]) {
      for (const [name, layout] of [["old", CARDS], ["placed", PLACED]] as const) {
        test(`shows ${name} cards whole at ${width} px in ${colorScheme}`, async ({ page }) => {
          await page.emulateMedia({ colorScheme });
          await page.setViewportSize({ width, height: 900 });
          const calls = await open(page, layout);
          await expect(page.getByText("Atualizado às 14:32", { exact: true })).toBeVisible();
          await page.evaluate(() => document.fonts.ready);
          await expect(async () => expectSound(await readCards(page), width)).toPass({ timeout: 5000 });
          const cards = await readCards(page);
          const find = (title: string) => cards.find((card) => card.title === title)!;
          const widthOf = (title: string) => find(title).right - find(title).left;
          if (name === "placed" && width >= 1024) {
            const [first] = cards;
            const column = (widthOf("Vendas por mês") + 16) / 12;
            for (const { title = "", grid } of layout) {
              if (!grid) continue;
              const { left, top, right, bottom } = find(title);
              expect(Math.abs(left - first.left - grid.x * column), title).toBeLessThanOrEqual(1);
              expect(Math.abs(right - left + 16 - grid.w * column), title).toBeLessThanOrEqual(1);
              expect([top - first.top, bottom - first.top], title).toEqual([grid.y * 96, (grid.y + grid.h) * 96 - 16]);
            }
            expect(find("Saldo das contas").left).toBeGreaterThan(find("Estoque · Milho").right);
          }
          if (width === 768) {
            const one = widthOf("Saldo das contas");
            for (const { title = "", grid, width: size } of layout) {
              const cells = grid?.w ?? (size ?? 1) * 4;
              expect(widthOf(title), title).toBeCloseTo(cells > 6 ? one * 2 + 16 : one, -1);
            }
          }
          await page.screenshot({ fullPage: true });
          expectSound(await readCards(page), width);
          expect(cards).toHaveLength(8);
          expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
          expect(await wcagViolations(page)).toEqual([]);
          expect(calls.filter((call) => /^(PUT|POST) \/dashboard/.test(call))).toEqual([]);
        });
      }
    }
  }

  test("keeps every card in its place while the values arrive", async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 900 });
    let release = () => {};
    await open(page, CARDS, new Promise((resolve) => (release = resolve)));
    await expect(page.locator("section[data-narrow]")).toHaveCount(8);
    await page.evaluate(() => document.fonts.ready);
    const placesOf = (cards: Seen) => {
      const [first] = cards;
      return cards.map(({ title, left, top, right, bottom }) => [title, left, top - first.top, right, bottom - first.top]);
    };
    const before = placesOf(await readCards(page));
    release();
    await expect(page.getByText("Atualizado às 14:32", { exact: true })).toBeVisible();
    expect(placesOf(await readCards(page))).toEqual(before);
  });

  test("opens everything that doesn't fit with the keyboard", async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 900 });
    await open(page, CARDS);
    const seeAll = page.getByRole("button", { name: `Ver tudo: ${LONG}` });
    await seeAll.focus();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: LONG });
    await expect(dialog).toContainText("Atenção: este card combina unidades diferentes (R$ e sc).");
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(seeAll).toBeFocused();
  });

  for (const width of [360, 1440]) {
    test(`shows a long number whole in "Ver tudo" at ${width} px`, async ({ page }) => {
      await page.setViewportSize({ width: 1440, height: 900 });
      const value = aValue({ id: cardId(1), value: "-90071992547409.90", unit: "brl_per_sc" });
      const card = aCard(1, { title: LONG, formula: LONG_FORMULA, grid: { x: 0, y: 0, w: 3, h: 2 } });
      await open(page, [card], undefined, [value]);
      const widest = await page.evaluateHandle(() => {
        const seen = { excess: 0 };
        const look = () => {
          for (const element of document.querySelectorAll("[role=dialog], [role=dialog] [data-card-needs]")) {
            seen.excess = Math.max(seen.excess, element.scrollWidth - element.clientWidth);
          }
          requestAnimationFrame(look);
        };
        look();
        return seen;
      });
      await page.getByRole("button", { name: `Ver tudo: ${LONG}` }).click();
      const dialog = page.getByRole("dialog", { name: LONG });
      await expect(dialog).toBeVisible();
      expect((await widest.jsonValue()).excess, "no frame shows the number cut").toBe(0);
      await page.setViewportSize({ width, height: 900 });
      await page.evaluate(() => document.fonts.ready);
      const tooWide = (elements: Element[]) => elements.map(({ scrollWidth, clientWidth }) => scrollWidth - clientWidth);
      await expect(async () => {
        expect(Math.max(...(await dialog.evaluateAll(tooWide)))).toBeLessThanOrEqual(0);
        expect(Math.max(...(await dialog.locator("[data-card-needs]").evaluateAll(tooWide)))).toBeLessThanOrEqual(0);
      }).toPass({ timeout: 5000 });
      await expect(dialog.locator("[data-card-needs]")).toHaveText("−R$\u00a090.071.992.547.409,90/sc");
    });
  }

  for (const reducedMotion of ["no-preference", "reduce"] as const) {
    test(`never paints a number cut while the page gets narrower, with motion: ${reducedMotion}`, async ({ page }) => {
      await page.emulateMedia({ reducedMotion });
      await page.setViewportSize({ width: 1440, height: 900 });
      const value = aValue({ id: cardId(1), value: "-123456789.10" });
      await open(page, [aCard(1, { title: "Saldo", grid: { x: 0, y: 0, w: 4, h: 2 } })], undefined, [value]);
      const number = page.locator("section[data-narrow] [data-card-needs]");
      await expect(number).toBeVisible();
      await page.evaluate(() => document.fonts.ready);
      const painted = await number.evaluateHandle((element) => {
        const seen = { excess: 0, widths: [] as number[] };
        const { port1, port2 } = new MessageChannel();
        port1.onmessage = ({ data }) => {
          if (data !== innerWidth) return;
          seen.excess = Math.max(seen.excess, element.scrollWidth - element.clientWidth);
          if (seen.widths.at(-1) !== element.clientWidth) seen.widths.push(element.clientWidth);
        };
        const look = () => {
          port2.postMessage(innerWidth);
          requestAnimationFrame(look);
        };
        look();
        return seen;
      });
      await page.setViewportSize({ width: 1024, height: 900 });
      await expect.poll(async () => (await painted.jsonValue()).widths.length).toBeGreaterThan(1);
      expect((await painted.jsonValue()).excess).toBeLessThanOrEqual(0);
    });
  }
});

async function edit(page: Page, cards = PLACED, values = VALUES) {
  const calls = await open(page, cards, undefined, values);
  await expect(page.getByText("Atualizado às 14:32", { exact: true })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
  await page.getByRole("button", { name: "Editar", exact: true }).click();
  await expect(page.getByRole("button", { name: "Salvar", exact: true })).toBeVisible();
  return calls;
}
const soundAt = (page: Page, width: number) =>
  expect(async () => expectSound(await readCards(page), width)).toPass({ timeout: 5000 });

test.describe("Editar on the dashboard's grid (G3b)", () => {
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width and colors");

  const expectNoWrites = (calls: string[]) =>
    expect(calls.filter((call) => /^(PUT|POST) \/dashboard/.test(call))).toEqual([]);

  for (const colorScheme of ["light", "dark"] as const) {
    for (const width of [1024, 1440]) {
      test(`moves and resizes with the keyboard and with buttons at ${width} px in ${colorScheme}`, async ({ page }, info) => {
        await page.emulateMedia({ colorScheme });
        await page.setViewportSize({ width, height: 900 });
        const calls = await edit(page);
        await soundAt(page, width);
        await page.screenshot({ fullPage: true, path: info.outputPath(`${width}-${colorScheme}-edit.png`) });
        expect(await wcagViolations(page)).toEqual([]);

        const handle = page.getByRole("button", { name: "Mover: Saldo das contas" });
        await handle.focus();
        await page.keyboard.press("Enter");
        for (const key of ["ArrowLeft", "ArrowDown", "ArrowDown", "Shift+ArrowRight", "ArrowDown", "ArrowDown"]) {
          await page.keyboard.press(key);
          await expect(handle).toBeFocused();
          await expect(handle).toBeInViewport({ ratio: 1 });
          await soundAt(page, width);
        }
        await page.screenshot({ fullPage: true, path: info.outputPath(`${width}-${colorScheme}-taken.png`) });
        expect(await wcagViolations(page)).toEqual([]);
        await page.keyboard.press("Enter");

        await page.getByRole("button", { name: "Ações do card Estoque · Milho" }).click();
        const panel = page.getByRole("dialog", { name: "Ações do card Estoque · Milho" });
        const right = panel.getByRole("button", { name: "Mover para a direita" });
        await panel.evaluate((element) => Promise.all(element.getAnimations().map(({ finished }) => finished)));
        const before = await right.boundingBox();
        await right.click();
        expect(await right.boundingBox(), "the button stays under the pointer").toEqual(before);
        await panel.getByRole("button", { name: "Pequeno" }).click();
        await panel.getByRole("button", { name: "Mais baixo" }).click();
        await soundAt(page, width);
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-buttons.png`) });
        expect(await wcagViolations(page)).toEqual([]);
        expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
        await page.keyboard.press("Escape");
        await expect(page.getByRole("button", { name: "Ações do card Estoque · Milho" })).toBeFocused();
        expectNoWrites(calls);
      });
    }
  }

  test("keeps the edit, and the way to save it, when the window gets narrow", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await edit(page);
    await page.getByRole("button", { name: "Mover: Saldo das contas" }).focus();
    for (const key of ["Enter", "ArrowDown", "Enter"]) await page.keyboard.press(key);
    for (const width of [768, 360, 320]) {
      await page.setViewportSize({ width, height: 900 });
      await soundAt(page, width);
      for (const name of ["Salvar", "Cancelar", "Desfazer"]) {
        await expect(page.getByRole("button", { name, exact: true })).toBeEnabled();
      }
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
    }
  });

  for (const width of [1280, 1440]) {
    test(`cuts no number and no sentence into another at ${width} px with the text at 200%`, async ({ page }, info) => {
      await page.setViewportSize({ width, height: 900 });
      await open(page, PLACED);
      await expect(page.getByText("Atualizado às 14:32", { exact: true })).toBeVisible();
      await page.evaluate(() => {
        document.documentElement.style.fontSize = "200%";
        return document.fonts.ready;
      });
      await expect(async () => expectSound(await readCards(page), width, 2)).toPass({ timeout: 5000 });
      await page.screenshot({ fullPage: true, path: info.outputPath(`text-200-${width}.png`) });
    });
  }

  test("can be used with the text at 200%", async ({ page }, info) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await edit(page);
    await page.evaluate(() => {
      document.documentElement.style.fontSize = "200%";
    });
    await expect(async () => expectSound(await readCards(page), 1440, 2)).toPass({ timeout: 5000 });
    await page.screenshot({ fullPage: true, path: info.outputPath("text-200.png") });
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    for (const { title = "" } of PLACED) {
      const card = page.getByRole("region", { name: title, exact: true });
      const heading = await card.getByRole("heading", { name: title, exact: true }).boundingBox();
      expect(heading!.width, `${title}: room for the title`).toBeGreaterThan(100);
      for (const name of [`Mover: ${title}`, `Ações do card ${title}`]) {
        const [box, own] = [await card.getByRole("button", { name }).boundingBox(), await card.boundingBox()];
        expect(box!.x, name).toBeGreaterThanOrEqual(own!.x - 1);
        expect(box!.x + box!.width, name).toBeLessThanOrEqual(own!.x + own!.width + 1);
      }
    }
    await page.getByRole("button", { name: "Ações do card Saldo das contas" }).click();
    const panel = page.getByRole("dialog", { name: "Ações do card Saldo das contas" });
    await panel.getByRole("button", { name: "Mais alto" }).click();
    await page.screenshot({ path: info.outputPath("text-200-buttons.png") });
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("asks before the browser's Back leaves an edit not saved", async ({ page }) => {
    await open(page, PLACED);
    await page.getByRole("link", { name: "Saldos", exact: true }).first().click();
    await expect(page).toHaveURL(/\/estoque\/saldos$/);
    await page.getByRole("link", { name: "Dashboard", exact: true }).first().click();
    await page.getByRole("button", { name: "Editar", exact: true }).click();
    await page.getByRole("button", { name: "Mover: Saldo das contas" }).focus();
    for (const key of ["Enter", "ArrowDown", "Enter"]) await page.keyboard.press(key);
    const save = page.getByRole("button", { name: "Salvar", exact: true });
    await expect(save).toBeEnabled();

    await pressBack(page);
    const question = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await question.getByRole("button", { name: "Voltar" }).click();
    await expect(question).toBeHidden();
    await expect(save).toBeEnabled();

    await pressBack(page);
    await question.getByRole("button", { name: "Descartar" }).click();
    await expect(page).toHaveURL(/\/estoque\/saldos$/);
  });

  test("asks only once when the page was reloaded before the edit", async ({ page }) => {
    await open(page, PLACED);
    await page.getByRole("link", { name: "Saldos", exact: true }).first().click();
    await expect(page).toHaveURL(/\/estoque\/saldos$/);
    await page.getByRole("link", { name: "Dashboard", exact: true }).first().click();
    await expect(page).toHaveURL(/\/painel$/);
    await page.reload();
    await waitForHydration(page);
    await page.getByRole("button", { name: "Editar", exact: true }).click();
    await page.getByRole("button", { name: "Mover: Saldo das contas" }).focus();
    for (const key of ["Enter", "ArrowDown", "Enter"]) await page.keyboard.press(key);
    await expect(page.getByRole("button", { name: "Salvar", exact: true })).toBeEnabled();
    const questions: string[] = [];
    page.on("dialog", (dialog) => {
      questions.push(dialog.type());
      return dialog.accept();
    });

    await pressBack(page);
    const question = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await question.getByRole("button", { name: "Descartar" }).click();
    await expect(page).toHaveURL(/\/estoque\/saldos$/);
    expect(questions).toEqual([]);
  });

  test("asks before the browser's Back leaves a card not saved", async ({ page }) => {
    await open(page, PLACED);
    await page.getByRole("link", { name: "Adicionar card", exact: true }).click();
    await expect(page).toHaveURL(/\/painel\/novo$/);
    const title = page.getByRole("textbox", { name: "Título" });
    await title.fill("Caixa de hoje");

    await pressBack(page);
    const question = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await question.getByRole("button", { name: "Continuar editando" }).click();
    await expect(question).toBeHidden();
    await expect(title).toHaveValue("Caixa de hoje");

    await pressBack(page);
    await question.getByRole("button", { name: "Descartar" }).click();
    await expect(page).toHaveURL(/\/painel$/);
  });

  test("keeps 24 cards sound at every step of a resize", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const cards = Array.from({ length: 24 }, (_, index) => aCard(index + 1, { title: `Card ${index + 1}` }));
    await edit(page, cards, cards.map(({ id }) => aValue({ id, value: "-123456789.10" })));
    const handle = page.getByRole("button", { name: "Mover: Card 2", exact: true });
    await handle.focus();
    await page.keyboard.press("Enter");
    for (const key of ["Shift+ArrowLeft", "Shift+ArrowRight", "Shift+ArrowRight", "Shift+ArrowDown", "Shift+ArrowDown", "ArrowLeft"]) {
      await page.keyboard.press(key);
      await soundAt(page, 1440);
      await expect(handle).toBeFocused();
    }
    await page.keyboard.press("Escape");
    await soundAt(page, 1440);
    expect((await readCards(page)).map(({ title }) => title)).toEqual(cards.map(({ title }) => title));
  });
});

async function cornersOf(page: Page, title: string) {
  const card = page.getByRole("region", { name: title, exact: true });
  await card.scrollIntoViewIfNeeded();
  const box = (await card.boundingBox())!;
  return { ...box, right: box.x + box.width, bottom: box.y + box.height };
}

test.describe("dragging on the dashboard's grid (G4)", () => {
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width and colors");

  for (const colorScheme of ["light", "dark"] as const) {
    for (const width of [1024, 1440]) {
      test(`moves and resizes with the mouse at ${width} px in ${colorScheme}`, async ({ page }, info) => {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.setViewportSize({ width, height: 900 });
        await edit(page);
        const before = await readCards(page);
        const status = page.getByRole("status").filter({ hasText: /coluna \d+, linha \d+/ });

        const stock = await cornersOf(page, "Estoque · Milho");
        const column = (stock.width + 16) / 6;
        const from = { x: stock.x + 60, y: stock.y + 120 };
        await page.mouse.move(from.x, from.y);
        await page.mouse.down();
        await page.mouse.move(from.x - column * 3, from.y + 20, { steps: 12 });
        await expect(status).toHaveText("Estoque · Milho, coluna 1, linha 1, 6 por 6");
        const card = page.getByRole("region", { name: "Estoque · Milho", exact: true });
        await expect(async () => {
          const [held, mark] = [await card.boundingBox(), await page.locator("[data-landing]").boundingBox()];
          expect(Math.abs(held!.x - (stock.x - column * 3)), "the card follows the pointer").toBeLessThanOrEqual(1);
          expect(Math.abs(held!.y - (stock.y + 20))).toBeLessThanOrEqual(1);
          expect(Math.abs(mark!.x - (stock.x - column * 3)), "the mark is on the cells").toBeLessThanOrEqual(1);
          expect(Math.abs(mark!.y - stock.y)).toBeLessThanOrEqual(1);
        }).toPass({ timeout: 5000 });
        const animated = () => [...document.querySelectorAll("section[data-card-id]")].flatMap((card) => card.getAnimations()).length;
        expect(await page.evaluate(animated)).toBe(0);
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-drag.png`) });

        await page.keyboard.press("Escape");
        await expect(page.locator("[data-landing]")).toHaveCount(0);
        await page.mouse.up();
        expect((await readCards(page)).map(({ title }) => title)).toEqual(before.map(({ title }) => title));
        await expect(page.getByRole("button", { name: "Salvar", exact: true })).toBeDisabled();
        expect(await page.evaluate(() => getSelection()?.toString()), "no text is selected").toBe("");

        const { right, bottom } = await cornersOf(page, "Estoque · Milho");
        await page.mouse.move(right - 8, bottom - 8);
        await page.mouse.down();
        for (const [x, y] of [[1, -1], [2, -2], [-1, -3], [-2, -3]]) {
          await page.mouse.move(right - 8 + column * x, bottom - 8 + 96 * y, { steps: 4 });
          await expect(async () => expectSound(asSeen(await readCards(page)), width)).toPass({ timeout: 5000 });
        }
        await expect(status).toHaveText("Estoque · Milho, coluna 4, linha 1, 4 por 3");
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-resize.png`) });
        await page.mouse.up();
        await soundAt(page, width);
        expect(await wcagViolations(page)).toEqual([]);
        expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      });
    }
  }

  test("scrolls the page when a card is held near its bottom, with 24 cards", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 700 });
    const cards = Array.from({ length: 24 }, (_, index) => aCard(index + 1, { title: `Card ${index + 1}` }));
    await edit(page, cards, cards.map(({ id }) => aValue({ id, value: "-123456789.10" })));
    await page.evaluate(() => scrollTo(0, document.querySelector("section[data-card-id]")!.getBoundingClientRect().top - 150));
    const { x, y } = await page.getByRole("region", { name: "Card 1", exact: true }).boundingBox().then((box) => box!);
    const before = await page.evaluate(() => scrollY);
    await page.mouse.move(x + 100, y + 90);
    await page.mouse.down();
    await page.mouse.move(x + 100, 690, { steps: 10 });
    await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(before + 300);
    await page.mouse.up();
    await soundAt(page, 1440);
    expect((await readCards(page))[0].title).not.toBe("Card 1");
  });

  test("stops scrolling at the end of the grid while the card is held", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 700 });
    await edit(page);
    const { x, y } = await cornersOf(page, "Saldo das contas");
    await page.mouse.move(x + 60, y + 90);
    await page.mouse.down();
    await page.mouse.move(x + 60, 690, { steps: 10 });
    const gridBottom = () =>
      page.evaluate(() => document.querySelector("section[data-card-id]")!.parentElement!.getBoundingClientRect().bottom);
    await expect.poll(gridBottom).toBeLessThanOrEqual(700);
    const height = await page.evaluate(() => document.documentElement.scrollHeight);
    const stopped = await page.evaluate(() => scrollY);
    await page.waitForTimeout(1000);
    expect(await page.evaluate(() => scrollY)).toBe(stopped);
    expect(await page.evaluate(() => document.documentElement.scrollHeight)).toBe(height);
    await page.mouse.up();
    await soundAt(page, 1440);
  });

  test("follows the wheel while the pointer is still", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    const cards = Array.from({ length: 24 }, (_, index) => aCard(index + 1, { title: `Card ${index + 1}` }));
    await edit(page, cards, cards.map(({ id }) => aValue({ id })));
    const from = await cornersOf(page, "Card 1");
    await page.mouse.move(from.x + 100, from.y + 90);
    await page.mouse.down();
    await page.mouse.move(from.x + 110, from.y + 90, { steps: 3 });
    const status = page.getByRole("status").filter({ hasText: /coluna \d+, linha \d+/ });
    await expect(status).toHaveText("Card 1, coluna 1, linha 1, 4 por 2");
    await page.mouse.wheel(0, 288);
    await expect(status).toHaveText(/^Card 1, coluna 1, linha [2-5],/);
    await expect(async () => {
      const held = await cornersOf(page, "Card 1");
      expect(Math.abs(held.x - from.x - 10)).toBeLessThanOrEqual(1);
      expect(Math.abs(held.y - from.y)).toBeLessThanOrEqual(1);
    }).toPass({ timeout: 5000 });
    await page.mouse.up();
  });

  test("neither takes nor drops the card with the click that ends a drag by the handle", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await edit(page);
    const handle = page.getByRole("button", { name: "Mover: Estoque · Milho" });
    const { width } = await cornersOf(page, "Estoque · Milho");
    const box = (await handle.boundingBox())!;
    const from = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    await page.mouse.move(from.x, from.y);
    await page.mouse.down();
    await page.mouse.move(from.x - ((width + 16) / 6) * 3, from.y, { steps: 10 });
    await page.mouse.up();
    await expect(page.getByText("Estoque · Milho, coluna 1, linha 1, 6 por 6")).toBeAttached();
    await expect(handle).toHaveAttribute("aria-pressed", "false");
    await handle.click();
    await expect(handle).toHaveAttribute("aria-pressed", "true");
    await handle.click();
    await expect(handle).toHaveAttribute("aria-pressed", "false");
    await page.getByRole("button", { name: "Desfazer" }).click();
    await expect(page.getByRole("button", { name: "Salvar", exact: true })).toBeDisabled();
  });
});

test.describe("the motion of a drag", () => {
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width");

  const PAIR = [
    aCard(1, { title: "Saldo das contas", grid: { x: 0, y: 0, w: 4, h: 2 } }),
    aCard(2, { title: "A receber", grid: { x: 4, y: 0, w: 4, h: 2 } }),
  ];

  for (const reducedMotion of ["no-preference", "reduce"] as const) {
    test(`moves the neighbour to its cell with motion set to ${reducedMotion}`, async ({ page }) => {
      await page.emulateMedia({ reducedMotion });
      await page.setViewportSize({ width: 1440, height: 900 });
      await edit(page, PAIR, [aValue({ id: cardId(1) }), aValue({ id: cardId(2) })]);
      const neighbour = page.getByRole("region", { name: "A receber", exact: true });
      const before = (await neighbour.boundingBox())!;
      await neighbour.evaluate((card) => {
        const animate = card.animate.bind(card);
        card.animate = (frames, timing) => {
          card.setAttribute("data-glided", "");
          return animate(frames, timing);
        };
      });
      const from = await cornersOf(page, "Saldo das contas");
      await page.mouse.move(from.x + 60, from.y + 90);
      await page.mouse.down();
      await page.mouse.move(from.x + 60 + from.width + 16, from.y + 90, { steps: 8 });
      await expect.poll(async () => (await neighbour.boundingBox())!.y).toBeCloseTo(before.y + 192, 0);
      await expect(neighbour).toHaveCSS("grid-row", "3 / span 2");
      await expect(page.locator("section[data-glided]")).toHaveCount(reducedMotion === "reduce" ? 0 : 1);
      await page.mouse.up();
      await expect(page.locator("[data-landing]")).toHaveCount(0);
    });
  }

  const ENDS: [string, (page: Page) => Promise<unknown>][] = [
    ["the drop", (page) => page.mouse.up()],
    ["Esc", (page) => page.keyboard.press("Escape")],
    [
      "a cancelled pointer",
      (page) =>
        page
          .locator("[data-grid]")
          .evaluate((grid) => grid.dispatchEvent(new PointerEvent("pointercancel", { bubbles: true, pointerId: 1 }))),
    ],
    [
      "another tab in front",
      (page) =>
        page.evaluate(() => {
          Object.defineProperty(document, "hidden", { configurable: true, value: true });
          document.dispatchEvent(new Event("visibilitychange"));
        }),
    ],
  ];
  for (const [name, end] of ENDS) {
    for (const mode of ["move", "resize"] as const) {
      test(`leaves nothing on the cards after ${name}, in a ${mode}`, async ({ page }) => {
        await page.setViewportSize({ width: 1440, height: 900 });
        await edit(page, PAIR, [aValue({ id: cardId(1) }), aValue({ id: cardId(2) })]);
        const from = await cornersOf(page, "Saldo das contas");
        const start = mode === "move" ? { x: from.x + 60, y: from.y + 90 } : { x: from.right - 8, y: from.bottom - 8 };
        await page.mouse.move(start.x, start.y);
        await page.mouse.down();
        await page.mouse.move(start.x + 300, start.y + 60, { steps: 8 });
        await expect(page.locator("[data-dragged]")).toHaveCount(1);
        await end(page);
        await expect
          .poll(() =>
            page.locator("[data-grid]").evaluate((grid) => ({
              children: grid.children.length,
              animations: grid.getAnimations({ subtree: true }).length,
              left: [...grid.children].filter((child) => {
                const { translate, zIndex, width, height } = (child as HTMLElement).style;
                const [own, box] = [getComputedStyle(child), getComputedStyle(child.firstElementChild ?? child)];
                const isStill = own.transform === "none" && own.willChange === "auto" && box.scale === "none";
                return translate || zIndex || width || height || child.hasAttribute("data-dragged") || !isStill;
              }).length,
            })),
          )
          .toEqual({ children: 4, animations: 0, left: 0 });
        await page.mouse.up();
      });
    }
  }
});

test.describe("the values that arrive", () => {
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width");

  for (const width of [390, 768]) {
    test(`make a card taller at ${width} px without any card sliding`, async ({ page }) => {
      await page.setViewportSize({ width, height: 900 });
      await page.addInitScript(() => {
        const animate = Element.prototype.animate;
        Element.prototype.animate = function (...how) {
          this.closest("[data-grid]")?.setAttribute("data-glided", "");
          return animate.apply(this, how);
        };
      });
      let release = () => {};
      await open(page, CARDS, new Promise((resolve) => (release = resolve)));
      const stock = page.getByRole("region", { name: "Estoque · Milho", exact: true });
      await expect(stock).toBeVisible();
      const before = (await stock.boundingBox())!.height;
      release();
      await expect(page.getByText("Atualizado às 14:32", { exact: true })).toBeVisible();
      await expect.poll(async () => (await stock.boundingBox())!.height).toBeGreaterThan(before);
      await expect(page.locator("[data-grid][data-glided]")).toHaveCount(0);
    });
  }
});

test.describe("the gallery of Editar (G5)", () => {
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width and colors");

  const NEW = "A receber em aberto";
  const showTop = async (list: Locator) => {
    await list.evaluate((element) => window.scrollBy(0, element.getBoundingClientRect().top - 110));
    await list.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
  };
  const openGallery = async (page: Page) => {
    await page.getByRole("button", { name: "Adicionar", exact: true }).click();
    const gallery = page.getByRole("complementary", { name: "Adicionar" });
    await expect(gallery.getByRole("button", { name: new RegExp(`^${NEW}`) })).toBeVisible();
    return gallery;
  };

  for (const colorScheme of ["light", "dark"] as const) {
    for (const width of [1024, 1440]) {
      test(`drags an element to the grid, and adds one with Enter, at ${width} px in ${colorScheme}`, async ({ page }, info) => {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.setViewportSize({ width, height: 900 });
        await edit(page);
        const gallery = await openGallery(page);
        await expect(gallery.getByRole("textbox", { name: "Buscar número ou gráfico" })).toBeFocused();
        await soundAt(page, width);
        expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
        expect(await wcagViolations(page)).toEqual([]);
        await showTop(gallery);
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-gallery.png`) });
        await expect(page.locator("[data-grid] p[data-card-item]").filter({ hasText: /^…/ })).toHaveCount(0);

        const item = (await gallery.getByRole("button", { name: new RegExp(`^${NEW}`) }).boundingBox())!;
        const grid = (await page.locator("[data-grid]").boundingBox())!;
        await page.mouse.move(item.x + 40, item.y + 10);
        await page.mouse.down();
        await page.mouse.move(item.x + 20, item.y + 10, { steps: 3 });
        await expect(page.locator("[data-landing]")).toHaveCount(0);
        await page.mouse.move(grid.x + 30, grid.y + 30, { steps: 15 });
        const added = page.getByRole("region", { name: NEW, exact: true });
        await expect(page.locator("[data-landing]")).toBeVisible();
        await expect(added).toContainText("1.234,50");
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-gallery-drag.png`) });
        await page.mouse.up();
        await expect(page.getByText(`${NEW}, coluna 1, linha 1, 4 por 2`)).toBeAttached();
        await expect(async () => {
          const [box, now] = [(await added.boundingBox())!, (await page.locator("[data-grid]").boundingBox())!];
          expect(Math.abs(box.x - now.x)).toBeLessThanOrEqual(1);
          expect(Math.abs(box.y - now.y)).toBeLessThanOrEqual(1);
        }).toPass({ timeout: 5000 });
        await soundAt(page, width);

        await gallery.getByRole("button", { name: /^Estoque/ }).focus();
        await page.keyboard.press("Enter");
        const panel = page.getByRole("complementary", { name: "Detalhes do número" });
        await expect(panel.getByRole("combobox", { name: "Produto" })).toBeFocused();
        await expect(page.getByRole("region", { name: "Estoque", exact: true })).toBeInViewport();
        await page.getByRole("button", { name: "Salvar", exact: true }).click();
        await expect(page.getByText("Falta escolher o produto em Estoque.")).toBeVisible();
        await expect(panel.getByRole("combobox", { name: "Produto" })).toBeFocused();
        await expect(panel.getByRole("combobox", { name: "Produto" })).toBeInViewport();
        expect(await wcagViolations(page)).toEqual([]);
        await soundAt(page, width);
        await showTop(panel);
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-panel.png`) });
      });
    }
  }

  for (const colorScheme of ["light", "dark"] as const) {
    test(`adds with a tap in a window that got narrow, in ${colorScheme}`, async ({ page }, info) => {
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.setViewportSize({ width: 1024, height: 900 });
      await edit(page);
      const gallery = await openGallery(page);
      for (const width of [768, 360, 320]) {
        await page.setViewportSize({ width, height: 900 });
        const item = gallery.getByRole("button", { name: new RegExp(`^${NEW}`) });
        await item.scrollIntoViewIfNeeded();
        if (width < 768) expect((await item.boundingBox())!.height).toBeGreaterThanOrEqual(44);
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-gallery.png`) });
        const before = await page.getByRole("region", { name: NEW, exact: true }).count();
        await item.click();
        await expect(page.getByRole("region", { name: NEW, exact: true })).toHaveCount(before + 1);
        await expect(page.getByRole("region", { name: NEW, exact: true }).last()).toBeInViewport();
        expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
        await soundAt(page, width);
      }
      expect(await wcagViolations(page)).toEqual([]);
    });
  }

  for (const width of [1024, 1440]) {
    test(`leaves room for the grid with the text at 200% at ${width} px`, async ({ page }, info) => {
      await page.setViewportSize({ width, height: 900 });
      await edit(page);
      const gallery = await openGallery(page);
      await page.evaluate(() => {
        document.documentElement.style.fontSize = "200%";
      });
      const expectRoom = async (name: string) => {
        const aside = page.getByRole("complementary", { name });
        expect(await aside.evaluate((element) => element.scrollWidth > element.clientWidth + 1)).toBe(false);
        await expect(async () => {
          const [list, grid] = [(await aside.boundingBox())!, (await page.locator("[data-grid]").boundingBox())!];
          const room = await aside.evaluate((element) => element.parentElement!.clientWidth);
          expect(grid.width, "the grid keeps most of the width").toBeGreaterThan(room * 0.55);
          expect(list.x >= grid.x + grid.width - 1 || grid.y >= list.y + list.height - 1, "side by side or stacked").toBe(true);
        }).toPass({ timeout: 5000 });
        expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      };
      await expectRoom("Adicionar");
      await showTop(gallery);
      await page.screenshot({ path: info.outputPath(`${width}-text-200-gallery.png`) });
      await gallery.getByRole("button", { name: /^Estoque/ }).click();
      await expect(page.getByRole("combobox", { name: "Produto" })).toBeFocused();
      await expectRoom("Detalhes do número");
      await showTop(page.getByRole("complementary", { name: "Detalhes do número" }));
      await page.screenshot({ path: info.outputPath(`${width}-text-200-panel.png`) });
    });
  }
});

test.describe("Editar on the phone (G6)", () => {
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width and colors");

  const titles = (page: Page) => page.locator("section[data-card-id] h3").allTextContents();

  for (const colorScheme of ["light", "dark"] as const) {
    for (const width of [320, 360, 768]) {
      test(`changes the order, and removes, at ${width} px in ${colorScheme}`, async ({ page }, info) => {
        await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
        await page.setViewportSize({ width, height: 900 });
        await edit(page);
        await expect(page.getByText("O tamanho se muda no computador.")).toBeVisible();
        await expect(page.getByRole("button", { name: "Mover: Saldo das contas" })).toBeHidden();
        const before = await titles(page);
        const up = page.getByRole("button", { name: "Subir o card Saldo das contas" });
        const size = (await up.boundingBox())!;
        expect(Math.min(size.width, size.height)).toBeGreaterThanOrEqual(44);
        const from = before.indexOf("Saldo das contas");
        await up.click();
        await expect(up.or(page.getByRole("button", { name: "Descer o card Saldo das contas" })).and(page.locator(":focus"))).toBeInViewport();
        const after = [...before];
        after.splice(from - 1, 0, ...after.splice(from, 1));
        expect(await titles(page)).toEqual(after);
        await soundAt(page, width);
        expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
        expect(await wcagViolations(page)).toEqual([]);
        await page.screenshot({ fullPage: true, path: info.outputPath(`${width}-${colorScheme}-phone.png`) });

        await page.getByRole("button", { name: "Ações do card Relação" }).click();
        const menu = page.getByRole("dialog", { name: "Ações do card Relação" });
        await expect(menu.getByRole("group")).toHaveCount(0);
        await page.screenshot({ path: info.outputPath(`${width}-${colorScheme}-phone-menu.png`) });
        await menu.getByRole("button", { name: "Remover" }).click();
        await expect(page.getByRole("region", { name: "Relação", exact: true })).toHaveCount(0);
        await page.getByRole("button", { name: "Desfazer" }).click();
        await expect(page.getByRole("region", { name: "Relação", exact: true })).toBeVisible();

        await page.setViewportSize({ width: 1440, height: 900 });
        await expect(page.getByRole("button", { name: "Mover: Saldo das contas" })).toBeVisible();
        await soundAt(page, 1440);
        const [first] = asSeen(await readCards(page));
        expect(first.title, "the computer's grid is the same").toBe(LONG);
      });
    }
  }

  test("slides the cards that change places, and the ones around a card that leaves or comes back", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 900 });
    await page.addInitScript(() => {
      const animate = Element.prototype.animate;
      Element.prototype.animate = function (frames, how) {
        const [from] = Array.isArray(frames) ? frames : [];
        if (this.matches("section[data-card-id]") && from?.transform) this.setAttribute("data-glided", String(from.transform));
        return animate.call(this, frames, how);
      };
    });
    await edit(page);
    const glided = () => page.locator("section[data-glided] h3").allTextContents();
    const expectGlides = async (act: () => Promise<void>, names: string[]) => {
      await page.evaluate(() => document.querySelectorAll("[data-glided]").forEach((card) => card.removeAttribute("data-glided")));
      await act();
      await expect.poll(glided).toEqual(expect.arrayContaining(names));
    };
    const [first, second, third] = await titles(page);
    const press = (name: string) => () => page.getByRole("button", { name, exact: true }).click();

    await expectGlides(press(`Descer o card ${first}`), [first, second]);
    expect((await titles(page)).slice(0, 2)).toEqual([second, first]);
    await expectGlides(press(`Subir o card ${first}`), [first, second]);
    await press(`Ações do card ${first}`)();
    const menu = page.getByRole("dialog", { name: `Ações do card ${first}` });
    await expectGlides(() => menu.getByRole("button", { name: "Remover" }).click(), [second, third]);
    await expect(page.getByRole("region", { name: first, exact: true })).toHaveCount(0);
    await expectGlides(press("Desfazer"), [second, third]);
    await expect(page.getByRole("region", { name: first, exact: true })).toBeVisible();
  });

  test("keeps the buttons of each card inside it with the text at 200%", async ({ page }, info) => {
    await page.setViewportSize({ width: 360, height: 900 });
    await edit(page);
    await page.evaluate(() => {
      document.documentElement.style.fontSize = "200%";
    });
    for (const name of ["Subir o card Saldo das contas", "Descer o card Saldo das contas", "Ações do card Saldo das contas"]) {
      const [box, own] = [
        (await page.getByRole("button", { name }).boundingBox())!,
        (await page.getByRole("region", { name: "Saldo das contas", exact: true }).boundingBox())!,
      ];
      expect(box.x, name).toBeGreaterThanOrEqual(own.x - 1);
      expect(box.x + box.width, name).toBeLessThanOrEqual(own.x + own.width + 1);
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.screenshot({ fullPage: true, path: info.outputPath("360-text-200-phone.png") });
  });
});

test.describe("dragging with a finger (G4)", () => {
  test.use({ hasTouch: true });
  test.skip(({ viewport }) => viewport?.width !== 1280, "each test sets its own width");

  test("drags by the handle, and leaves the scroll of the page to the rest of the card", async ({ page, context }) => {
    await page.setViewportSize({ width: 1024, height: 700 });
    await edit(page);
    const session = await context.newCDPSession(page);
    const swipe = async (from: { x: number; y: number }, by: { x: number; y: number }) => {
      await session.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [from] });
      for (let step = 1; step <= 10; step += 1) {
        const point = { x: from.x + (by.x * step) / 10, y: from.y + (by.y * step) / 10 };
        await session.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: [point] });
        await page.waitForTimeout(16);
      }
      await session.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
    };
    const save = page.getByRole("button", { name: "Salvar", exact: true });
    await page.evaluate(() => scrollTo(0, document.querySelector("section[data-card-id]")!.getBoundingClientRect().top - 150));

    const body = await cornersOf(page, "Estoque · Milho");
    const before = await page.evaluate(() => scrollY);
    await swipe({ x: body.x + 80, y: body.y + 250 }, { x: 0, y: -150 });
    await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(before + 50);
    await expect(save).toBeDisabled();

    await page.waitForTimeout(1000);
    await page.evaluate((top) => scrollTo(0, top), before);
    const column = (body.width + 16) / 6;
    const handle = (await page.getByRole("button", { name: "Mover: Estoque · Milho" }).boundingBox())!;
    await swipe({ x: handle.x + handle.width / 2, y: handle.y + handle.height / 2 }, { x: -column * 3, y: 0 });
    await expect(page.getByText("Estoque · Milho, coluna 1, linha 1, 6 por 6")).toBeAttached();
    await expect(save).toBeEnabled();
    expect(await page.evaluate(() => scrollY)).toBe(before);
    await soundAt(page, 1024);
  });
});
