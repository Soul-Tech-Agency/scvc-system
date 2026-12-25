import { expect, test, type Page } from "@playwright/test";

import { aProduct, aStockBalance, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { sessionEndsOnUnauthorized } from "./support/session-ends";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const diesel = aProduct({ id: "d1", name: "Diesel S10", category: "fuel", subcategory: "diesel_s10", unit: "liter" });
const dieselBalance = aStockBalance({
  company_id: owner.id,
  product_id: "d1",
  product_name: "Diesel S10",
  category: "fuel",
  subcategory: "diesel_s10",
  unit: "liter",
  harvest_id: null,
  harvest_name: null,
  quantity: 3_000_000,
  value: 1_830_000,
  average_cost: 610,
});

const lost = () => ({
  status: 401,
  body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
});

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /products": () => ({ status: 200, body: pageOf([diesel], 20) }),
    "GET /products/*": () => ({ status: 200, body: { data: diesel } }),
    "GET /stock-balances": () => ({ status: 200, body: pageOf([dieselBalance], 100) }),
    "GET /harvests": () => ({ status: 200, body: pageOf([]) }),
    "GET /partners": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, sessionEndsOnUnauthorized(handlers(extra)));
  await page.goto(path);
  await waitForHydration(page);
}

test.describe("Estoque and the session", () => {
  test("sends a 401 on the balances to /entrar and keeps the path to come back", async ({ page }) => {
    await open(page, "/estoque/saldos", { "GET /stock-balances": lost });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Festoque%2Fsaldos&motivo=sessao$/);
  });

  test("sends a 401 on registering a movement to /entrar with the form's address", async ({ page }) => {
    await open(page, "/estoque/movimentos/novo?tipo=exit&produto=d1", { "POST /movements": lost });

    await page.getByRole("textbox", { name: "Quantidade" }).fill("1");
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Festoque%2Fmovimentos%2Fnovo%3Ftipo%3Dexit%26produto%3Dd1&motivo=sessao$/);
  });

  test("shows the forbidden state on a 403 from the balances", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/saldos", {
      "GET /stock-balances": () => ({
        status: 403,
        body: errorBody("forbidden", "Você não tem permissão para esta ação."),
      }),
    });

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows a server failure on the balances with a retry that loads them", { tag: "@visual" }, async ({ page }) => {
    let calls = 0;
    await open(page, "/estoque/saldos", {
      "GET /stock-balances": (request) => {
        if (new URL(request.url()).searchParams.get("negative") === "true") {
          return { status: 200, body: pageOf([], 1) };
        }
        calls += 1;
        return calls <= 3
          ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
          : { status: 200, body: pageOf([dieselBalance], 20) };
      },
    });

    // A 500 is retried twice (lib/query-client.ts shouldRetry, 1 s + 2 s backoff) before the error shows.
    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByRole("table", { name: "Saldos de estoque" }).or(page.getByRole("list", { name: "Saldos de estoque" }))).toBeVisible();
  });

  test("shows the negative-balance notice beside the list's error when only the list fails", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/estoque/saldos", {
      "GET /stock-balances": (request) =>
        new URL(request.url()).searchParams.get("negative") === "true"
          ? { status: 200, body: { data: [dieselBalance], meta: { page: 1, per_page: 1, total: 2 } } }
          : { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") },
    });

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    await expect(page.getByText("2 saldos negativos.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Tentar de novo" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps what was typed when the movement fails with a server error", async ({ page }) => {
    await open(page, "/estoque/movimentos/novo?tipo=exit&produto=d1", {
      "POST /movements": () => ({ status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }),
    });

    await page.getByRole("textbox", { name: "Quantidade" }).fill("1200");
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page.getByText(/^Não recebemos a resposta do servidor\./)).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue("1200");
    await expect(page.getByRole("button", { name: "Registrar saída" })).toBeEnabled();
    await expect(page).toHaveURL(/\/estoque\/movimentos\/novo/);
  });

  test("shows a 409 on registering as a toast and keeps the form", async ({ page }) => {
    await open(page, "/estoque/movimentos/novo?tipo=exit&produto=d1", {
      "POST /movements": () => ({
        status: 409,
        body: errorBody("conflict", "Dois registros ao mesmo tempo. Tente de novo."),
      }),
    });

    await page.getByRole("textbox", { name: "Quantidade" }).fill("5");
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page.getByText("Dois registros ao mesmo tempo. Tente de novo.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Quantidade" })).toHaveValue("5");
  });
});
