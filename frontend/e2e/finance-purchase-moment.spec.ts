import { expect, test, type Page } from "@playwright/test";

import { aBoardPrice } from "@/features/finance/test/factories";
import { errorBody, pageOf } from "@/test/factories";

import { SHORT, daysFromToday, expectAccessible, id, open } from "./finance-commerce-world";
import { chooseFirstOption } from "./support/combobox";
import type { Handlers } from "./support/mock-api";
import { answerNote } from "./support/producer-note";

const morning = aBoardPrice({ id: id(41), effective_at: "2026-03-10T11:00:00Z", price_per_sack: 12_000 });
const afternoon = aBoardPrice({ id: id(42), effective_at: "2026-03-10T17:00:00Z", price_per_sack: 12_150 });
const dayPrices: Handlers = { "GET /board-prices": () => ({ status: 200, body: pageOf([afternoon, morning]) }) };

const dateBox = (page: Page) => page.getByRole("textbox", { name: "Data da compra" });
const timeBox = (page: Page) => page.getByRole("textbox", { name: "Hora da compra" });
const submit = (page: Page) => page.getByRole("button", { name: "Registrar compra", exact: true });
const br = (date: string) => date.split("-").reverse().join("/");

function brasiliaTime(instant: number): string {
  return new Intl.DateTimeFormat("pt-BR", { timeZone: "America/Sao_Paulo", hour: "2-digit", minute: "2-digit" }).format(instant);
}

async function fillGrain(page: Page) {
  await chooseFirstOption(page, page.getByRole("combobox", { name: "Produtor" }));
  await chooseFirstOption(page, page.getByRole("combobox", { name: "Produto", exact: true }));
  await expect(page.getByRole("combobox", { name: "Safra" })).toContainText("Soja 2025/26");
  await page.getByRole("textbox", { name: "Quantidade" }).fill("200");
  await answerNote(page);
}

test.beforeEach(() => {
  test.skip(test.info().project.name !== "desktop", "each test sets its own width and theme");
});

for (const width of [360, 1024]) {
  for (const colorScheme of ["light", "dark"] as const) {
    test.describe(`The moment of a purchase at ${width} px in ${colorScheme}`, () => {
      test.beforeEach(async ({ page }) => {
        await page.setViewportSize({ width, height: 800 });
        await page.emulateMedia({ colorScheme });
      });

      test("the form takes the last lousa whatever the time typed", async ({ page }, info) => {
        test.slow();
        let body: unknown = null;
        await open(page, "/comercial/compras/nova", SHORT, {
          ...dayPrices,
          "POST /purchases": (request) => {
            body = request.postDataJSON();
            return { status: 422, body: errorBody("board_price_not_in_effect", "Essa lousa não estava em vigor nesse horário para este produto.") };
          },
        });
        await expect(timeBox(page)).toHaveValue(/^\d{2}:\d{2}$/);
        const [date, time] = [await dateBox(page).boundingBox(), await timeBox(page).boundingBox()];
        expect(Math.abs((date?.y ?? 0) - (time?.y ?? 100))).toBeLessThanOrEqual(2);
        if (width === 360) expect(time?.height ?? 0).toBeGreaterThanOrEqual(44);
        await fillGrain(page);
        const line = page.getByText(/^Lousa usada: R\$\s121,50 · desde 14:00 de 10\/03\/2026$/);
        await expect(line).toBeVisible();
        await expectAccessible(page);

        await dateBox(page).fill("10/03/2026");
        await expect(timeBox(page)).toHaveValue("");
        await submit(page).click();
        await expect(page.getByText("Informe a hora da compra.")).toBeVisible();
        await expect(timeBox(page)).toBeFocused();
        await expectAccessible(page);

        await timeBox(page).fill("11:00");
        await expect(line).toBeVisible();
        await page.screenshot({ fullPage: true, path: info.outputPath(`form-${width}-${colorScheme}.png`) });
        await submit(page).click();
        await expect(page.getByText("Confira o preço e envie de novo.")).toBeVisible();
        await expect(line).toBeFocused();
        await expectAccessible(page);
        expect(body).toMatchObject({
          purchased_on: "2026-03-10",
          purchased_at: "2026-03-10T11:00:00-03:00",
          spot_price: { board_price_id: afternoon.id },
        });
      });

      test("the due date starts on the company's term, changes, and goes back to it", async ({ page }) => {
        const term = { business_days: 5, due_on: daysFromToday(7) };
        let body: unknown = null;
        await open(page, "/comercial/compras/nova", SHORT, (world) => ({
          ...dayPrices,
          "GET /finance/default-due": () => ({ status: 200, body: { data: { sale: null, purchase: term } } }),
          "POST /purchases": (request) => {
            body = request.postDataJSON();
            return { status: 201, body: { data: world.pendingPurchase } };
          },
        }));
        await fillGrain(page);
        const due = page.getByRole("textbox", { name: "Vencimento", exact: true });
        await expect(due).toHaveValue(br(term.due_on));
        await expect(due).toHaveAccessibleDescription(
          `A conta a pagar vence em ${br(term.due_on)}: 5 dias úteis depois da compra, o prazo padrão da companhia.`,
        );
        await expectAccessible(page);

        await due.fill(br(daysFromToday(30)));
        await expect(due).toHaveAccessibleDescription(
          `A conta a pagar vence em ${br(daysFromToday(30))}. O padrão seria ${br(term.due_on)}.`,
        );
        const back = page.getByRole("button", { name: "Usar o padrão" });
        if (width === 360) expect((await back.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(44);
        await expectAccessible(page);
        await back.click();
        await expect(due).toBeFocused();
        await expect(due).toHaveValue(br(term.due_on));
        await submit(page).click();
        await expect.poll(() => body).toMatchObject({ due_on: term.due_on });
      });

      test("the page and Definir preço show the hour of the purchase", async ({ page }, info) => {
        await open(page, `/comercial/compras/${id(11)}`, SHORT, (world) => ({
          ...dayPrices,
          "GET /purchases/*": () => ({
            status: 200,
            body: { data: { ...world.pendingPurchase, purchased_on: "2026-03-10", purchased_at: "2026-03-10T14:00:00Z" } },
          }),
        }));
        await expect(page.getByText("Ana · 10/03/2026 às 11:00", { exact: true })).toBeVisible();
        await expect(page.getByText("10/03/2026 às 11:00", { exact: true })).toBeVisible();
        await expectAccessible(page);
        await page.getByRole("status").getByRole("button", { name: "Definir preço" }).click();
        const dialog = page.getByRole("dialog", { name: "Definir o preço da compra de Soja" });
        await expect(dialog.getByText(/^Lousa usada: R\$\s121,50 · desde 14:00 de 10\/03\/2026$/)).toBeVisible();
        await expect(dialog.getByRole("combobox", { name: "Lousa usada" })).toHaveCount(0);
        await expectAccessible(page);
        await page.screenshot({ path: info.outputPath(`dialog-${width}-${colorScheme}.png`) });
      });
    });
  }
}

test("a device clock behind is corrected with the server's time", async ({ page }) => {
  await page.clock.setFixedTime(Date.now() - 600_000);
  await open(page, "/comercial/compras/nova", SHORT, dayPrices);
  await expect
    .poll(async () => {
      const shown = await timeBox(page).inputValue();
      return [brasiliaTime(Date.now() - 60_000), brasiliaTime(Date.now()), brasiliaTime(Date.now() + 2_000)].includes(shown);
    })
    .toBe(true);
});
