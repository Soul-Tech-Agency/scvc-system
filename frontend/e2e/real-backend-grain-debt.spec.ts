import { expect, test, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  grain,
  newPartner,
  newWorld,
  picture,
  sacks,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

type Withdrawal = {
  id: string;
  quantity: number;
  charged_quantity: number;
  uncovered_quantity: number;
  charge: { value: number | null } | null;
};

const REASON = "Acerto combinado com o produtor";

async function producerWithStock(page: Page, label: string) {
  const world = await newWorld(page, label);
  const soy = await grain(world);
  const producer = await newPartner(world, "Produtor E2E", "producer");
  const move = (kind: "entry" | "exit", count: number, owner?: string) =>
    api(world, "post", "/movements", {
      kind,
      reason: "Teste de navegador",
      confirm_negative_balance: kind === "exit" ? true : undefined,
      lines: [{ product_id: soy.productId, harvest_id: soy.harvestId, owner_id: owner, quantity: sacks(count) }],
    });
  await move("entry", 1_000);
  await move("entry", 100, producer.id);
  return { world, take: (count: number) => move("exit", count, producer.id) };
}

async function withdrawalOf(world: World, count: number): Promise<Withdrawal> {
  let found: Withdrawal | undefined;
  await expect
    .poll(
      async () => {
        const rows = await api<Withdrawal[]>(world, "get", "/withdrawals?per_page=50");
        found = rows.find((row) => row.quantity === sacks(count));
        return found !== undefined;
      },
      { timeout: 30_000 },
    )
    .toBe(true);
  return found as Withdrawal;
}

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

test("charges the fee only on what was the producer's, and nothing on an uncovered withdrawal", async ({ page }) => {
  test.setTimeout(150_000);
  const { world, take } = await producerWithStock(page, "retirada");
  await take(150);
  const partly = await withdrawalOf(world, 150);
  expect(partly).toMatchObject({ charged_quantity: sacks(100), uncovered_quantity: sacks(50) });

  await open(page, `/comercial/retiradas/${partly.id}`);
  await expect(page.getByText("A taxa de secagem e limpeza por saca, sobre 100,00 sc.")).toBeVisible();
  await expect(page.getByText(/^Na hora da saída, 50,00\ssc passaram do saldo do produtor e não pagam a taxa/)).toBeVisible();
  await page.getByRole("button", { name: "Definir taxa", exact: true }).first().click();
  const dialog = page.getByRole("dialog");
  await dialog.getByRole("textbox", { name: "Taxa de secagem e limpeza" }).fill("2,00");
  await expect(dialog.getByText("Valor: 100,00 sc × R$ 2,00 = R$ 200,00.").first()).toBeVisible();
  await expect(dialog.getByText("50,00 sc são grão a comprar e não entram no valor.").first()).toBeVisible();
  await checkAccessible(page);
  await picture(page, "01-retirada-definir-taxa");
  await dialog.getByRole("button", { name: "Definir taxa", exact: true }).click();

  await expect(page.getByText("Taxa definida.")).toBeVisible();
  await expect(
    page.getByText("A retirada está registrada: R$ 200,00 a receber de Produtor E2E, com a taxa de R$ 2,00 por saca sobre 100,00 sc."),
  ).toBeVisible();
  await expect(page.getByText("Grão a comprar", { exact: true }).first()).toBeVisible();
  expect((await withdrawalOf(world, 150)).charge?.value).toBe(20_000);
  await checkAccessible(page);
  await picture(page, "02-retirada-maior-que-o-saldo");

  await take(10);
  const uncovered = await withdrawalOf(world, 10);
  expect(uncovered).toMatchObject({ charged_quantity: 0, uncovered_quantity: sacks(10) });
  await open(page, `/comercial/retiradas/${uncovered.id}`);
  await expect(page.getByText("Não há: o grão a comprar não paga a taxa.")).toBeVisible();
  await expect(page.getByRole("button", { name: "Definir taxa" })).toHaveCount(0);
  await checkAccessible(page);
  await picture(page, "03-retirada-toda-grao-a-comprar");

  await open(page, "/comercial/retiradas");
  await expect(page.getByText("50,00 sc a comprar").filter({ visible: true })).toBeVisible();
  await checkAccessible(page);
  await picture(page, "04-retiradas-lista");
  await page.setViewportSize({ width: 360, height: 800 });
  await expect(page.getByText("50,00 sc a comprar").filter({ visible: true })).toBeVisible();
  await picture(page, "05-retiradas-lista-celular");
});

test("does not charge a grain debt, undoes it, and hides the negative balance notice", async ({ page }) => {
  test.setTimeout(150_000);
  const { take } = await producerWithStock(page, "divida");
  await take(150);

  await open(page, "/estoque/dividas-de-grao");
  await page.getByRole("button", { name: "Ações da dívida de Produtor E2E, Soja E2E, Safra E2E" }).click();
  await page.getByRole("menuitem", { name: "Não cobrar" }).click();
  const waive = page.getByRole("alertdialog", { name: "Não cobrar" });
  await waive.getByRole("textbox", { name: "Motivo" }).fill(REASON);
  await checkAccessible(page);
  await picture(page, "06-divida-nao-cobrar");
  await waive.getByRole("button", { name: "Não cobrar", exact: true }).click();
  await expect(page.getByText(/50,00\ssc de Produtor E2E não serão cobrados\. A dívida foi encerrada\./)).toBeVisible();
  await expect(page.getByRole("heading", { name: "Nenhuma dívida de grão em aberto" })).toBeVisible();

  await page.getByRole("tab", { name: "Histórico" }).click();
  const table = page.getByRole("table", { name: "Histórico das dívidas de grão" });
  const waived = table.getByRole("row").filter({ hasText: REASON }).first();
  await expect(waived).toContainText("Não cobrado");
  await expect(waived).toContainText("50,00");
  await checkAccessible(page);
  await picture(page, "07-divida-historico");
  await page.getByRole("button", { name: /^Estornar o “Não cobrado”/ }).click();
  const undo = page.getByRole("alertdialog", { name: "Estornar o “Não cobrado”" });
  await undo.getByRole("textbox", { name: "Motivo" }).fill("Lançado no produtor errado");
  await undo.getByRole("button", { name: "Estornar", exact: true }).click();
  await expect(page.getByText("“Não cobrado” estornado. O produto voltou ao estoque da companhia.")).toBeVisible();
  await expect(page.getByText(/^Estornado por /).filter({ visible: true }).first()).toBeVisible();
  await expect(page.getByRole("tab", { name: "Em aberto, 1" })).toBeVisible();
  await picture(page, "08-divida-estornada");
  await page.setViewportSize({ width: 360, height: 800 });
  await expect(page.getByText(/^Estornado por /).filter({ visible: true }).first()).toBeVisible();
  await picture(page, "09-divida-historico-celular");
  await page.setViewportSize({ width: 1280, height: 720 });

  await open(page, "/");
  const bell = page.getByRole("banner").getByRole("button", { name: /^Avisos: \d+$/ });
  await expect(bell).toBeVisible({ timeout: 30_000 });
  await bell.click();
  const notices = page.getByRole("dialog", { name: "Avisos" });
  const dismiss = notices.getByRole("button", { name: "Estou ciente: Saldo negativo" });
  await expect(dismiss).toBeVisible();
  await checkAccessible(page);
  await picture(page, "10-sininho-estou-ciente");
  await dismiss.click();
  await expect(page.getByText("Aviso escondido para você.")).toBeVisible();
  await expect(dismiss).toHaveCount(0);
});
