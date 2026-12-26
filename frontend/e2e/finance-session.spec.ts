import { expect, test, type Page } from "@playwright/test";

import {
  accountPageOf,
  ACCOUNT_ID,
  FREIGHT_ID,
  INPUT_PURCHASE_ID,
  PARTNER_ID,
  TITLE_ID,
  aCategory,
  aFreight,
  aSettlement,
  aTitle,
  aTransaction,
  anAccount,
  anInputPurchase,
} from "@/features/finance/test/factories";
import { aPartner, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";
import { sessionEndsOnUnauthorized } from "./support/session-ends";

const LOST_ANSWER_TEXT = "Não recebemos a resposta do servidor. O registro pode ter sido salvo.";
const INTERNAL_TEXT = "Erro interno. Tente novamente.";

const lost = () => ({
  status: 401,
  body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
});
const internal = () => ({ status: 500, body: errorBody("internal", INTERNAL_TEXT) });

const title = aTitle();

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /accounts": () => ({ status: 200, body: accountPageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: PARTNER_ID, name: "CPFL" })]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: aPartner({ id: PARTNER_ID, name: "CPFL" }) } }),
    "GET /transactions": () => ({ status: 200, body: pageOf([aTransaction()], 20) }),
    "GET /titles": (request) => {
      const query = new URL(request.url()).searchParams;
      const totals = { open_amount: 184_000, overdue_amount: 0 };
      if (query.get("status") === "overdue" && query.get("per_page") === "1") {
        return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0, totals } } };
      }
      return { status: 200, body: { data: [title], meta: { page: 1, per_page: 20, total: 1, totals } } };
    },
    "GET /titles/*": () => ({ status: 200, body: { data: title } }),
    "GET /freights/*": () => ({ status: 200, body: { data: aFreight() } }),
    "GET /input-purchases/*": () => ({ status: 200, body: { data: anInputPurchase() } }),
    "GET /movements": () => ({ status: 200, body: pageOf([]) }),
    "GET /invoices": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, sessionEndsOnUnauthorized(handlers(extra)));
  await page.goto(path);
  await waitForHydration(page);
}

async function fillOutflow(page: Page) {
  await page.getByRole("textbox", { name: "Valor" }).fill("38,00");
  await page.getByRole("textbox", { name: "Descrição" }).fill("Tarifa bancária");
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: "Energia" }).click();
}

test.describe("Financeiro and the session", () => {
  test("sends a 401 on the accounts to /entrar and keeps the path to come back", async ({ page }) => {
    await open(page, "/financeiro/contas", { "GET /accounts": lost });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Ffinanceiro%2Fcontas&motivo=sessao$/);
  });

  test("sends a 401 on registering a lançamento to /entrar with the form's address", async ({ page }) => {
    await open(page, `/financeiro/lancamentos/novo?tipo=saida&conta=${ACCOUNT_ID}`, { "POST /transactions": lost });

    await fillOutflow(page);
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Ffinanceiro%2Flancamentos%2Fnovo%3Ftipo%3Dsaida%26conta%3D.+&motivo=sessao$/);
  });

  test("sends a 401 on giving a baixa to /entrar", async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, { "POST /settlements": lost });

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();

    await expect(page).toHaveURL(new RegExp(`/entrar\\?retorno=%2Ffinanceiro%2Fcontas-a-pagar%2F${TITLE_ID}&motivo=sessao$`));
  });

  test("shows the forbidden state on a 403 from the extrato", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/financeiro/lancamentos", {
      "GET /transactions": () => ({
        status: 403,
        body: errorBody("forbidden", "Você não tem permissão para esta ação."),
      }),
    });

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows a server failure on the contas with a retry that loads them", { tag: "@visual" }, async ({ page }) => {
    let failing = true;
    await open(page, "/financeiro/contas-a-pagar", {
      "GET /titles": (request) => {
        const query = new URL(request.url()).searchParams;
        const totals = { open_amount: 184_000, overdue_amount: 0 };
        if (query.get("per_page") === "1") {
          return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 0, totals } } };
        }
        return failing
          ? internal()
          : { status: 200, body: { data: [title], meta: { page: 1, per_page: 20, total: 1, totals } } };
      },
    });

    // A 500 is retried twice (lib/query-client.ts shouldRetry, 1 s + 2 s backoff): ~4.5 s before the error shows.
    await expect(page.getByText(INTERNAL_TEXT)).toBeVisible({ timeout: 15_000 });
    expect(await wcagViolations(page)).toEqual([]);
    failing = false;
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByRole("link", { name: "Energia de setembro" }).first()).toBeVisible();
  });

  test("keeps what was typed when the lançamento fails with a server error", async ({ page }) => {
    await open(page, `/financeiro/lancamentos/novo?tipo=saida&conta=${ACCOUNT_ID}`, {
      "POST /transactions": internal,
    });

    await fillOutflow(page);
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page.getByRole("alert").filter({ hasText: LOST_ANSWER_TEXT })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Valor" })).toHaveValue("38,00");
    await expect(page.getByRole("textbox", { name: "Descrição" })).toHaveValue("Tarifa bancária");
    await expect(page.getByRole("combobox", { name: "Categoria" })).toContainText("Energia");
    await expect(page.getByRole("button", { name: "Registrar saída" })).toBeEnabled();
    await expect(page).toHaveURL(/\/financeiro\/lancamentos\/novo/);
  });

  test("keeps what was typed when the connection fails while registering a conta", async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/nova?parceiro=${PARTNER_ID}`);
    await page.route("**/titles", (route) =>
      route.request().method() === "POST" ? route.abort("failed") : route.fallback(),
    );

    await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de setembro");
    await page.getByRole("combobox", { name: "Categoria" }).click();
    await page.getByRole("option", { name: "Energia" }).click();
    await page.getByRole("textbox", { name: "Valor total" }).fill("1.840,00");
    await page.getByRole("button", { name: "Registrar conta a pagar" }).click();

    await expect(page.getByRole("alert").filter({ hasText: LOST_ANSWER_TEXT })).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Descrição" })).toHaveValue("Energia de setembro");
    await expect(page.getByRole("textbox", { name: "Valor total" })).toHaveValue("1.840,00");
    await expect(page.getByRole("button", { name: "Registrar conta a pagar" })).toBeEnabled();
  });

  test("shows the connection failure of a baixa inside the dialog and keeps the values", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`);
    await page.route("**/settlements", (route) =>
      route.request().method() === "POST" ? route.abort("failed") : route.fallback(),
    );

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await dialog.getByRole("textbox", { name: "Valor pago" }).fill("1.000,00");
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();

    await expect(dialog.getByRole("alert")).toContainText(LOST_ANSWER_TEXT);
    await expect(dialog.getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.000,00");
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows a 409 on registering as a toast and keeps the form", async ({ page }) => {
    await open(page, `/financeiro/lancamentos/novo?tipo=saida&conta=${ACCOUNT_ID}`, {
      "POST /transactions": () => ({
        status: 409,
        body: errorBody("conflict", "A categoria foi removida ao mesmo tempo. Tente de novo."),
      }),
    });

    await fillOutflow(page);
    await page.getByRole("button", { name: "Registrar saída" }).click();

    await expect(page.getByText("A categoria foi removida ao mesmo tempo. Tente de novo.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Valor" })).toHaveValue("38,00");
  });

  test("puts the API's date refusal under Data and focuses it", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/financeiro/lancamentos/novo?tipo=saida&conta=${ACCOUNT_ID}`, {
      "POST /transactions": () => ({
        status: 422,
        body: errorBody("invalid", "A data não pode ser antes da abertura da conta (01/10/2026).", "occurred_on"),
      }),
    });

    await fillOutflow(page);
    await page.getByRole("button", { name: "Registrar saída" }).click();

    const date = page.getByRole("textbox", { name: "Data" });
    await expect(date).toHaveAccessibleDescription(/A data não pode ser antes da abertura da conta \(01\/10\/2026\)\./);
    await expect(date).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the API's refusal of a baixa inside the dialog and keeps it open", async ({ page }) => {
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
      "POST /settlements": () => ({
        status: 403,
        body: errorBody("forbidden", "Você não tem permissão para esta ação."),
      }),
    });

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();

    await expect(dialog.getByRole("alert")).toContainText("Você não tem permissão para esta ação.");
    await expect(dialog).toBeVisible();
  });

  test("reloads the conta from the Atualizar of a baixa that met a conflict", async ({ page }) => {
    let reads = 0;
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
      "GET /titles/*": () => {
        reads += 1;
        return { status: 200, body: { data: title } };
      },
      "POST /settlements": () => ({
        status: 409,
        body: errorBody("conflict", "A conta mudou ao mesmo tempo."),
      }),
    });

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();

    await expect(dialog.getByRole("alert")).toContainText("Esta conta foi alterada por outra pessoa. Atualize e tente de novo.");
    const before = reads;
    await dialog.getByRole("button", { name: "Atualizar" }).click();
    await expect.poll(() => reads).toBeGreaterThan(before);
    await expect(dialog.getByRole("alert")).toHaveCount(0);
  });

  test("closes the dialog of a baixa when the conta is gone and says so in a toast", async ({ page }) => {
    const notFound = { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    let gone = false;
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
      "GET /titles/*": () => (gone ? notFound : { status: 200, body: { data: title } }),
      "POST /settlements": () => {
        gone = true;
        return notFound;
      },
    });

    await page.getByRole("button", { name: "Dar baixa", exact: true }).click();
    const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
    await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();

    await expect(page.getByText("Registro não encontrado.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
  });

  test("shows the not-found state of a conta, a freight, and a purchase that are gone", { tag: "@visual" }, async ({ page }) => {
    const gone = () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") });
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, { "GET /titles/*": gone });
    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para contas a pagar" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await mockApi(page, handlers({ "GET /freights/*": gone }));
    await page.goto(`/financeiro/fretes/${FREIGHT_ID}`);
    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para fretes" })).toBeVisible();

    await mockApi(page, handlers({ "GET /input-purchases/*": gone }));
    await page.goto(`/financeiro/compras-de-insumos/${INPUT_PURCHASE_ID}`);
    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para compras de insumos" })).toBeVisible();
  });

  test("disables the removal of a conta with a baixa and says why", async ({ page }) => {
    const settled = aTitle({ has_settlements: true, settlements: [aSettlement()] });
    await open(page, `/financeiro/contas-a-pagar/${TITLE_ID}`, {
      "GET /titles/*": () => ({ status: 200, body: { data: settled } }),
    });

    await page.getByRole("button", { name: "Mais ações" }).click();
    await expect(page.getByRole("menuitem", { name: /Remover/ })).toHaveAttribute("aria-disabled", "true");
    await expect(page.getByRole("menuitem", { name: /Remover/ })).toHaveAccessibleDescription("Estorne as baixas antes.");
    await page.keyboard.press("Escape");
  });
});
