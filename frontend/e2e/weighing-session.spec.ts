import { expect, test, type Page } from "@playwright/test";

import { errorBody } from "@/test/factories";

import { sessionEndsOnUnauthorized } from "./support/session-ends";
import { mockApi, owner, storeActiveCompany, type Handlers } from "./support/mock-api";
import { waitForHydration } from "./support/hydration";
import { expectAccessible, posted, rejected, weighing } from "./weighing-mock";

const lost = () => ({
  status: 401,
  body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
});

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, sessionEndsOnUnauthorized(weighing(extra)));
  await page.goto(path);
  await waitForHydration(page);
}

test.describe("Balança and the session", () => {
  test("sends a 401 on the tickets list to /entrar and keeps the path to come back", async ({ page }) => {
    await open(page, "/balanca/tickets", { "GET /tickets": lost });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fbalanca%2Ftickets&motivo=sessao$/);
  });

  test("sends a 401 on the scales list to /entrar", async ({ page }) => {
    await open(page, "/balanca/balancas", { "GET /scales": lost });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fbalanca%2Fbalancas&motivo=sessao$/);
  });

  test("sends a 401 on registering a scale to /entrar with the form's address", async ({ page }) => {
    await open(page, "/balanca/balancas/nova", { "POST /scales": lost });

    await page.getByRole("textbox", { name: "Nome" }).fill("Balança do porto");
    await page.getByRole("button", { name: "Cadastrar balança" }).click();

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fbalanca%2Fbalancas%2Fnova&motivo=sessao$/);
  });

  test("sends a 401 on correcting a ticket to /entrar with the form's address", async ({ page }) => {
    await open(page, `/balanca/tickets/${rejected.id}/corrigir`, { "PATCH /tickets/*": lost });

    await page.getByRole("textbox", { name: "Código do ticket" }).fill("99999");
    await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Código errado");
    await page.getByRole("button", { name: "Salvar correção" }).click();

    await expect(page).toHaveURL(new RegExp(`/entrar\\?retorno=%2Fbalanca%2Ftickets%2F${rejected.id}%2Fcorrigir&motivo=sessao$`));
  });

  test("sends a 401 on the undo of a launch to /entrar", async ({ page }) => {
    await open(page, `/balanca/tickets/${posted.id}`, { "POST /tickets/*/revert": lost });

    await page.getByRole("button", { name: "Desfazer lançamento" }).click();
    await page.getByRole("alertdialog").getByRole("textbox", { name: "Motivo" }).fill("Peso errado");
    await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer lançamento" }).click();

    await expect(page).toHaveURL(new RegExp(`/entrar\\?retorno=%2Fbalanca%2Ftickets%2F${posted.id}&motivo=sessao$`));
  });

  test("shows the forbidden state on a 403 from the tickets", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/balanca/tickets", {
      "GET /tickets": () => ({ status: 403, body: errorBody("forbidden", "Você não tem permissão para esta ação.") }),
    });

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the API's message in a toast on a 403 while correcting, and keeps what was typed", async ({ page }) => {
    await open(page, `/balanca/tickets/${rejected.id}/corrigir`, {
      "PATCH /tickets/*": () => ({
        status: 403,
        body: errorBody("forbidden", "Só uma pessoa pode corrigir um ticket."),
      }),
    });

    await page.getByRole("textbox", { name: "Código do ticket" }).fill("99999");
    await page.getByRole("textbox", { name: "Motivo da correção" }).fill("Código errado");
    await page.getByRole("button", { name: "Salvar correção" }).click();

    await expect(page.getByText("Só uma pessoa pode corrigir um ticket.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Código do ticket" })).toHaveValue("99999");
    await expect(page).toHaveURL(/\/corrigir$/);
  });

  test("keeps what was typed on a server failure while registering a scale", async ({ page }) => {
    await open(page, "/balanca/balancas/nova", {
      "POST /scales": () => ({ status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }),
    });

    await page.getByRole("textbox", { name: "Nome" }).fill("Balança do porto");
    await page.getByRole("button", { name: "Cadastrar balança" }).click();

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Balança do porto");
    await expect(page.getByRole("button", { name: "Cadastrar balança" })).toBeEnabled();
  });

  test("keeps what was typed when the connection fails while registering a scale", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, weighing());
    await page.goto("/balanca/balancas/nova");
    await waitForHydration(page);
    await page.route("**/scales", (route) => (route.request().method() === "POST" ? route.abort("failed") : route.fallback()));

    await page.getByRole("textbox", { name: "Nome" }).fill("Balança do porto");
    await page.getByRole("button", { name: "Cadastrar balança" }).click();

    await expect(page.getByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Balança do porto");
  });

  test("asks for the company when the API says one is required", async ({ page }) => {
    await open(page, "/balanca/tickets", {
      "GET /tickets": () => ({ status: 400, body: errorBody("company_required", "Escolha a companhia.") }),
    });

    await expect(page.getByRole("dialog")).toBeVisible();
  });
});
