import { expect, test } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import { api, checkAccessible, grain, newPartner, newWorld, picture } from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

test("registers a manual ticket with discounts, which waits for approval and then enters the stock", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "manual");
  await grain(world);
  await newPartner(world, "Produtor E2E", "producer");

  await page.goto("/balanca/tickets/novo");
  await waitForHydration(page);
  const next = page.getByRole("button", { name: "Continuar", exact: true });
  await page.getByRole("radio", { name: "Entrada" }).check();
  await page.getByRole("combobox", { name: "Produto", exact: true }).click();
  await page.getByRole("option", { name: /^Soja E2E/ }).click();
  await page.getByRole("combobox", { name: "Produtor" }).click();
  await page.getByRole("option", { name: /^Produtor E2E/ }).click();
  await page.getByRole("textbox", { name: "Placa do cavalo" }).fill("ABC1D23");
  await next.click();
  await page.getByRole("textbox", { name: "Peso bruto" }).fill("30000");
  await page.getByRole("textbox", { name: "Tara" }).fill("10000");
  await page.getByRole("textbox", { name: "Hora da 2ª pesagem" }).fill("00:01");
  await checkAccessible(page);
  await page.getByRole("button", { name: /^Mais dados/ }).click();
  await page.getByRole("textbox", { name: "Umidade" }).fill("2");
  await page.getByRole("textbox", { name: "Impureza" }).fill("1");
  await page.getByRole("radio", { name: "Balança fora do ar" }).check();
  await expect(page.getByText(/Total dos descontos: 600\skg · Peso final 19\.400\skg/)).toBeVisible();
  await checkAccessible(page);
  await picture(page, "13-ticket-manual-descontos");
  await next.click();
  await page.getByRole("button", { name: "Registrar ticket", exact: true }).click();

  await expect(page).toHaveURL(/\/balanca\/tickets\/[0-9a-f-]{36}$/);
  await expect(page.getByRole("heading", { level: 2, name: "Lançamento manual" })).toBeVisible();
  const discounts = page.getByRole("table", { name: "Descontos do ticket" });
  await expect(discounts.getByRole("row", { name: /Umidade/ })).toContainText("400");
  await expect(discounts.getByRole("row", { name: /Impureza/ })).toContainText("200");
  const weights = page.getByRole("table", { name: "Pesos do ticket" });
  await expect(weights.getByRole("row", { name: /Peso final/ })).toContainText("19.400");
  await expect(page.getByText(/^Este ticket foi digitado à mão\. Ele só entra no estoque depois/)).toBeVisible();
  await expect(page.getByRole("button", { name: "Recusar ticket" })).toBeVisible();
  const inStock = async () =>
    (await api<{ quantity: number }[]>(world, "get", "/stock-balances?per_page=100"))
      .filter((row) => row.quantity !== 0)
      .map((row) => row.quantity);
  expect(await inStock()).toEqual([]);
  await checkAccessible(page);
  await picture(page, "14-ticket-manual-esperando-aprovacao");

  await page.getByRole("button", { name: "Aprovar", exact: true }).click();
  const approval = page.getByRole("alertdialog", { name: /^Aprovar o ticket manual / });
  await approval.getByRole("button", { name: "Aprovar", exact: true }).click();
  await expect.poll(inStock, { timeout: 30_000 }).toEqual([19_400_000]);
});

test("lists the tickets in progress at the scale", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await newWorld(page, "andamento");
  const scale = await api<{ id: string }>(world, "post", "/scales", {
    name: "Balança E2E",
    responsible_user_id: world.userId,
  });
  await api(
    world,
    "put",
    `/scales/${scale.id}/open-tickets`,
    {
      tickets: [
        {
          external_id: "9001",
          situation: "weighing",
          scale_code: "9001",
          direction: "inbound",
          product_name: "SOJA EM GRAO",
          producer_name: "Produtor Um",
          gross_weight_kg: 33_000,
          first_weighing_at: new Date(Date.now() - 3_600_000).toISOString(),
        },
        {
          external_id: "9002",
          situation: "awaiting_final_weight",
          scale_code: "9002",
          direction: "outbound",
          product_name: "SOJA EM GRAO",
          customer_name: "Cliente Um",
          tare_weight_kg: 15_000,
          first_weighing_at: new Date(Date.now() - 1_800_000).toISOString(),
        },
      ],
    },
    204,
  );

  await page.goto("/balanca/tickets");
  await waitForHydration(page);
  const section = page.getByRole("region", { name: "Em andamento na balança (2)" });
  await expect(section.getByRole("listitem").filter({ hasText: "9001" })).toContainText(/Pesando/);
  await expect(section.getByRole("listitem").filter({ hasText: "9001" })).toContainText("33.000");
  await expect(section.getByRole("listitem").filter({ hasText: "9002" })).toContainText("Aguardando o peso final");
  await expect(section.getByText("Ainda não terminaram a pesagem e não entram no estoque.")).toBeVisible();
  await checkAccessible(page);
  await picture(page, "15-tickets-em-andamento");
});
