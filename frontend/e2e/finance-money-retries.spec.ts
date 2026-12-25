import { expect, test, type Page, type Request } from "@playwright/test";

import {
  ACCOUNT_ID,
  TITLE_ID,
  aCashBox,
  aCategory,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Reply } from "./support/mock-api";

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "A tentativa anterior já foi salva. Confira na lista antes de registrar outro.";
const TOTAL = 184_000;

async function openPage(page: Page, path: string, accounts = [anAccount()]) {
  const world = { saved: new Map<string, string>(), paid: 0, version: 3 };
  const save = (request: Request, data: unknown): Reply => {
    const key = request.headers()["idempotency-key"] ?? "";
    const body = `${request.url()} ${request.postData()}`;
    const earlier = world.saved.get(key);
    if (earlier === body) return { status: 200, body: { data } };
    if (earlier !== undefined) return { status: 422, body: errorBody("idempotency_key_reused", REUSED) };
    world.saved.set(key, body);
    return { status: 201, body: { data } };
  };
  const settle = (request: Request): Reply => {
    const sent = request.postDataJSON() as { version: number; amount: number };
    const known = world.saved.has(request.headers()["idempotency-key"] ?? "");
    if (!known && sent.version !== world.version) return { status: 409, body: errorBody("conflict", "A conta mudou.") };
    const reply = save(request, aSettlement());
    if (reply.status === 201) {
      world.version += 1;
      world.paid += sent.amount;
    }
    return reply;
  };
  const title = () =>
    aTitle({
      version: world.version,
      settled_amount: world.paid,
      open_amount: TOTAL - world.paid,
      installments: [anInstallment({ amount: TOTAL, settled: world.paid, open: TOTAL - world.paid })],
    });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: pageOf(accounts) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /transactions": () => ({ status: 200, body: pageOf([aTransaction()], 20) }),
    "GET /titles/*": () => ({ status: 200, body: { data: title() } }),
    "POST /settlements": settle,
    "POST /transactions": (request) => save(request, aTransaction()),
    "POST /accounts/*/transfer": (request) =>
      save(request, { transfer_id: "t1", outgoing: aTransaction(), incoming: aTransaction() }),
  });
  let dropped = false;
  await page.route(/\/(settlements|transactions|transfer)$/, async (route) => {
    const request = route.request();
    if (request.method() !== "POST" || dropped) {
      await route.fallback();
      return;
    }
    dropped = true;
    if (request.url().endsWith("/settlements")) settle(request);
    else save(request, null);
    await route.abort("connectionreset");
  });
  page.on("dialog", (dialog) => void dialog.accept());
  await page.goto(path);
  return world;
}

async function expectFocusedAlert(page: Page, text: string) {
  const alert = page.getByRole("alert").filter({ hasText: text });
  await expect(alert).toBeFocused();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Sending a baixa again after the answer was lost", () => {
  async function openDialog(page: Page, amount: string) {
    await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await expect(dialog.getByRole("combobox", { name: "Pagar com a conta" })).toContainText("Sicredi Principal");
    await dialog.getByRole("textbox", { name: "Valor pago" }).fill(amount);
    return dialog;
  }

  test("says it was already saved and pays once", async ({ page }) => {
    const world = await openPage(page, `/financeiro/contas-a-pagar/${TITLE_ID}`);
    const dialog = await openDialog(page, "500,00");
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expectFocusedAlert(page, LOST);

    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expect(page.getByText(ALREADY_SAVED)).toBeVisible();
    await expect(dialog).toHaveCount(0);
    expect(world.paid).toBe(50_000);
  });

  test("asks before a second one when the page was reloaded", async ({ page }) => {
    const world = await openPage(page, `/financeiro/contas-a-pagar/${TITLE_ID}`);
    const first = await openDialog(page, "500,00");
    await first.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expectFocusedAlert(page, LOST);

    await page.reload();
    const dialog = await openDialog(page, "500,00");
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
    await expectFocusedAlert(page, REUSED);
    expect(world.paid).toBe(50_000);

    await dialog.getByRole("button", { name: "Registrar como novo" }).click();
    await expect(page.getByText("Baixa registrada.")).toBeVisible();
    expect(world.paid).toBe(100_000);
  });
});

test.describe("Sending a lançamento again after the answer was lost", () => {
  async function fill(page: Page) {
    await page.getByRole("textbox", { name: "Valor" }).fill("38,00");
    await page.getByRole("textbox", { name: "Descrição" }).fill("Tarifa bancária");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Energia" }).click();
  }

  test("asks before a second one when the page was reloaded", async ({ page }) => {
    const world = await openPage(page, `/financeiro/lancamentos/novo?tipo=saida&conta=${ACCOUNT_ID}`);
    await fill(page);
    await page.getByRole("button", { name: "Registrar saída" }).click();
    await expectFocusedAlert(page, LOST);

    await page.reload();
    await fill(page);
    await page.getByRole("button", { name: "Registrar saída" }).click();
    await expectFocusedAlert(page, ALREADY_SAVED);
    expect(world.saved.size).toBe(1);

    await page.getByRole("button", { name: "Registrar como novo" }).click();
    await expect(page.getByText("Saída registrada.")).toBeVisible();
    expect(world.saved.size).toBe(2);
  });
});

test("asks before a second transfer when the page was reloaded after the answer was lost", async ({ page }) => {
  const world = await openPage(page, `/financeiro/lancamentos/novo?tipo=transferencia&conta=${ACCOUNT_ID}`, [
    anAccount(),
    aCashBox(),
  ]);
  const send = async () => {
    await page.getByRole("combobox", { name: "Entra na conta" }).click();
    await page.getByRole("option", { name: /^Caixa/ }).click();
    await page.getByRole("textbox", { name: "Valor" }).fill("38,00");
    await page.getByRole("button", { name: "Transferir" }).click();
  };
  await send();
  await expectFocusedAlert(page, LOST);

  await page.reload();
  await send();
  await expectFocusedAlert(page, ALREADY_SAVED);
  expect(world.saved.size).toBe(1);

  await page.getByRole("button", { name: "Registrar como novo" }).click();
  await expect(page.getByText("Transferência registrada.")).toBeVisible();
  expect(world.saved.size).toBe(2);
});
