import { expect, test } from "@playwright/test";

import { SOY_ID, aBoardPrice } from "@/features/finance/test/factories";
import { pageOf } from "@/test/factories";

import { nextNumberReads, walkToDelivery } from "./finance-brokerage-world";
import { SHORT, id, open } from "./finance-commerce-world";
import { waitForContent } from "./support/loading";

const BRASILIA = "America/Sao_Paulo";

function brasiliaToday(): string {
  return new Intl.DateTimeFormat("en-CA", { timeZone: BRASILIA }).format(new Date());
}

function brasiliaTodayText(): string {
  return brasiliaToday().split("-").reverse().join("/");
}

for (const zone of ["Pacific/Kiritimati", "Pacific/Pago_Pago"]) {
  test.describe(`The comercial for a browser in ${zone}`, () => {
    test.use({ timezoneId: zone });

    test("shows the lousa in Brasília time and posts the moment with the Brasília offset", async ({ page }) => {
      let body: Record<string, unknown> | null = null;
      await open(page, "/comercial/lousa", SHORT, {
        "GET /board-prices": () => ({
          status: 200,
          body: pageOf([aBoardPrice({ effective_at: "2026-03-10T17:00:00Z", created_at: "2026-03-10T17:02:00Z" })], 20),
        }),
        "POST /board-prices": (request) => {
          body = request.postDataJSON() as Record<string, unknown>;
          return { status: 201, body: { data: aBoardPrice() } };
        },
      });
      const content = page.getByRole("main");
      await expect(content).toContainText("10/03/2026 14:00");
      await expect(content).toContainText("10/03/2026 14:02");
      await expect(page.getByText("10/03/2026 14:00").first()).toBeVisible();

      await page.getByRole("button", { name: "Atualizar a lousa de Soja" }).click();
      const dialog = page.getByRole("dialog", { name: "Lançar lousa" });
      await expect(dialog.getByRole("textbox", { name: "Data" })).toHaveValue(brasiliaTodayText());
      await dialog.getByRole("textbox", { name: "Hora" }).fill("00:00");
      await dialog.getByRole("textbox", { name: "Preço por saca" }).pressSequentially("12300");
      await dialog.getByRole("button", { name: "Lançar lousa", exact: true }).click();
      await expect.poll(() => body).not.toBeNull();
      expect(body).toMatchObject({
        product_id: SOY_ID,
        price_per_sack: 12_300,
        effective_at: `${brasiliaToday()}T00:00:00-03:00`,
      });
    });

    test("starts the forms on the day of Brasília", async ({ page }) => {
      test.slow();
      await open(page, "/comercial/compras/nova", SHORT);
      await waitForContent(page);
      await expect(page.getByRole("textbox", { name: "Data da compra" })).toHaveValue(brasiliaTodayText());
      const { world } = await open(page, "/comercial/contratos/novo", SHORT, nextNumberReads);
      await waitForContent(page);
      await walkToDelivery(page, world.harvest.name);
      await expect(page.getByRole("textbox", { name: "De", exact: true })).toHaveValue(brasiliaTodayText());
    });

    test("accepts the day of Brasília as a purchase date and refuses the day after", async ({ page }) => {
      await open(page, "/comercial/compras/nova", SHORT);
      const date = page.getByRole("textbox", { name: "Data da compra" });
      const [year, month, day] = brasiliaToday().split("-").map(Number);
      const tomorrow = new Date(Date.UTC(year ?? 2026, (month ?? 1) - 1, (day ?? 1) + 1));
      const tomorrowText = `${String(tomorrow.getUTCDate()).padStart(2, "0")}/${String(tomorrow.getUTCMonth() + 1).padStart(2, "0")}/${tomorrow.getUTCFullYear()}`;
      await date.fill(tomorrowText);
      await date.blur();
      await expect(page.getByText("A data não pode ser no futuro.")).toBeVisible();
      await date.fill(brasiliaTodayText());
      await date.blur();
      await expect(page.getByText("A data não pode ser no futuro.")).toHaveCount(0);
    });

    test("tells the closing day of a contract in Brasília time", async ({ page }) => {
      await open(page, `/comercial/contratos/${id(3)}`, SHORT, (world) => ({
        "GET /contracts/*": () => ({
          status: 200,
          body: { data: { ...world.closed, closed_at: "2026-03-20T01:30:00Z" } },
        }),
      }));
      await expect(page.getByText(/^Este contrato foi encerrado em 19\/03\/2026\./)).toBeVisible();
    });

    test("tells the date a lousa used in a purchase in Brasília time", async ({ page }) => {
      await open(page, `/comercial/compras/${id(10)}`, SHORT, (world) => ({
        "GET /purchases/*": () => ({
          status: 200,
          body: {
            data: {
              ...world.spot,
              spot_price: { ...(world.spot.spot_price ?? { board_price_id: "b", board_price: 12_000, premium: 150 }), board_price_effective_at: "2026-03-11T01:00:00Z" },
            },
          },
        }),
      }));
      await expect(page.getByText(/\(desde 22:00 de 10\/03\/2026\)/)).toBeVisible();
    });
  });
}
