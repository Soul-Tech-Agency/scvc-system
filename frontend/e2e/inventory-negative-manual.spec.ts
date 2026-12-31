import { expect, test, type Page, type Request } from "@playwright/test";

import { aMovement, aPartner, aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import { continueTo } from "./inventory-steps";
import { waitForAnimations, wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const PRODUCT_STEP = "Produto e quantidade";
const UNCONFIRMED =
  "O produtor não tem essa quantidade deste produto no estoque. Se lançar assim, o saldo dele fica negativo.";
const COMPANY_SHORT = "Saldo insuficiente no estoque da companhia.";

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const joao = aPartner({ id: "pj", name: "João da Silva" });

function dieselBalance(ownerId: string | null, quantity: number) {
  return aStockBalance({
    company_id: owner.id,
    product_id: "d1",
    product_name: "Diesel S10",
    category: "fuel",
    subcategory: "diesel_s10",
    unit: "liter",
    owner_id: ownerId,
    owner_name: ownerId ? joao.name : null,
    harvest_id: null,
    harvest_name: null,
    quantity,
    negative: quantity < 0,
  });
}

type Sent = Record<string, unknown>;

function balancesFor(request: Request) {
  const query = new URL(request.url()).searchParams;
  if (query.get("owner_id") === "pj") return [dieselBalance("pj", -1_500_000)];
  if (query.get("company_stock") === "true") return [dieselBalance(null, 3_000_000)];
  return [];
}

function refuse(sent: Sent[], code: string, message: string, ownerId: string | null, current: number): Handlers {
  return {
    "POST /movements": (request) => {
      const body = request.postDataJSON() as Sent;
      sent.push(body);
      if (code === "negative_balance_unconfirmed" && body.confirm_negative_balance === true) {
        return { status: 201, body: { negative_balances: [], data: aMovement() } };
      }
      const lines = body.lines as { quantity: number }[];
      const error = errorBody(code, message, "lines.0.quantity").error;
      return {
        status: 422,
        body: {
          error: {
            ...error,
            balance: {
              index: 0,
              line: 0,
              product_id: "d1",
              owner_id: ownerId,
              harvest_id: null,
              unit: "liter",
              current,
              resulting: current - lines[0].quantity,
            },
          },
        },
      };
    },
  };
}

async function open(page: Page, path: string, extra: Handlers) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf([diesel], 20) }),
    "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
    "GET /stock-balances": (request) => ({ status: 200, body: pageOf(balancesFor(request), 100) }),
    "GET /harvests": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([joao]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: joao } }),
    "GET /movements": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  });
  await page.goto(path);
}

async function fillCorrection(page: Page) {
  await page.getByRole("radio", { name: "Correção de dono ou safra" }).check();
  await continueTo(page, PRODUCT_STEP);
  await expect(page.getByText("Disponível: −1.500 L")).toBeVisible();
  await page.getByRole("textbox", { name: "Quantidade" }).fill("500");
}

test.describe("Registrar movimento — a partner may go below zero on a correction or a decrease (#82 S1)", () => {
  test("partner already negative: warns, confirms with current and resulting, resends with the flag, and saves", { tag: "@visual" }, async ({ page }) => {
    const sent: Sent[] = [];
    await open(
      page,
      "/estoque/movimentos/novo?tipo=transfer&produto=d1&dono=pj",
      refuse(sent, "negative_balance_unconfirmed", UNCONFIRMED, "pj", -1_500_000),
    );

    await fillCorrection(page);
    await expect(page.getByText("O saldo de João da Silva vai ficar negativo.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Usar tudo" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    await continueTo(page, "Para onde");
    await page.getByRole("textbox", { name: "Motivo", exact: true }).fill("Lançado no dono errado");
    await page.getByRole("button", { name: "Registrar transferência" }).click();

    const dialog = page.getByRole("alertdialog", { name: "O saldo de João da Silva vai ficar mais negativo" });
    await expect(dialog).toBeVisible();
    await expect(
      dialog.getByText("Saldo de João da Silva em Diesel S10: hoje −1.500 L; depois deste lançamento, −2.000 L."),
    ).toBeVisible();
    await expect(dialog.getByText("Quantidade deste lançamento: 500 L.")).toBeVisible();
    await expect(dialog.getByText("Destino: Estoque da companhia, que fica com 3.500 L.")).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(sent).toHaveLength(1);
    expect(sent[0]).not.toHaveProperty("confirm_negative_balance");

    await dialog.getByRole("button", { name: "Lançar assim" }).click();

    await expect(page).toHaveURL(/\/estoque\/movimentos$/);
    expect(sent).toHaveLength(2);
    expect(sent[1]).toEqual({ ...sent[0], confirm_negative_balance: true });
  });

  test("unconfirmed: the dialog shows the balances, and Voltar keeps the form and saves nothing", async ({ page }) => {
    const sent: Sent[] = [];
    await open(
      page,
      "/estoque/movimentos/novo?tipo=transfer&produto=d1&dono=pj",
      refuse(sent, "negative_balance_unconfirmed", UNCONFIRMED, "pj", -1_500_000),
    );

    await fillCorrection(page);
    await continueTo(page, "Para onde");
    await page.getByRole("textbox", { name: "Motivo", exact: true }).fill("Lançado no dono errado");
    await page.getByRole("button", { name: "Registrar transferência" }).click();
    const dialog = page.getByRole("alertdialog", { name: "O saldo de João da Silva vai ficar mais negativo" });
    await expect(dialog.getByText(/hoje −1\.500\sL; depois deste lançamento, −2\.000\sL\./)).toBeVisible();
    await dialog.getByRole("button", { name: "Voltar" }).click();

    await expect(dialog).toHaveCount(0);
    await expect(page).toHaveURL(/\/estoque\/movimentos\/novo/);
    expect(sent).toHaveLength(1);
  });

  test("company stock: no warning, no dialog, blocked under Quantidade with or without trying", async ({ page }) => {
    const sent: Sent[] = [];
    await open(
      page,
      "/estoque/movimentos/novo?tipo=adjustment&produto=d1",
      refuse(sent, "insufficient_stock", COMPANY_SHORT, null, 3_000_000),
    );

    await page.getByRole("radio", { name: "Diminuir o saldo" }).check();
    await continueTo(page, PRODUCT_STEP);
    await expect(page.getByText("Disponível: 3.000 L")).toBeVisible();
    await page.getByRole("textbox", { name: "Quantidade" }).fill("5000");
    await page.getByRole("textbox", { name: "Motivo" }).fill("Contagem");
    await expect(page.getByText(/vai ficar negativo/)).toHaveCount(0);
    await page.getByRole("button", { name: "Registrar ajuste" }).click();

    await expect(page.getByText(new RegExp(COMPANY_SHORT))).toBeVisible();
    await expect(page.getByRole("alertdialog")).toHaveCount(0);
    await expect(page).toHaveURL(/\/estoque\/movimentos\/novo/);
    expect(sent).toHaveLength(1);
  });
});
