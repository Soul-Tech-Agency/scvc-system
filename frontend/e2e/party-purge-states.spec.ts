import { expect, test, type Page } from "@playwright/test";

import { aCompany, errorBody } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { API_URL, horizontalOverflow, mockApi, storeActiveCompany } from "./support/mock-api";
import {
  PURGE_AT_TEXT,
  SCHEDULED,
  activePurgeApi,
  removedCompany,
  removedPurgeApi,
} from "./party-purge-mock";

async function expectClean(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

async function failConfirmationConnection(page: Page) {
  await page.route(`${API_URL}/auth/company-purge-confirmations`, (route) =>
    route.request().method() === "OPTIONS" ? route.fallback() : route.abort("connectionrefused"),
  );
}

test.describe("Apagar a companhia, states", () => {
  test("says it is registering, then that the request has not appeared, and lets the person ask again", { tag: "@visual" }, async ({
    page,
  }) => {
    await page.clock.install();
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi({}, { schedulesOnConfirm: false });
    const calls = await mockApi(page, handlers);
    await page.goto("/companhia/apagar?pedido=p1&canal=whatsapp");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();

    await page.keyboard.type("012345");

    await expect(page.getByText("Código confirmado. Estamos registrando o pedido.")).toBeVisible();
    await expectClean(page);

    const stalled = page.getByText("O pedido ainda não apareceu");
    await expect(async () => {
      await page.clock.runFor(1500);
      await expect(stalled).toBeVisible({ timeout: 500 });
    }).toPass({ timeout: 25_000 });
    await expect(
      page.getByText(
        "Confirmamos o código, mas a companhia ainda não mostra a data. Pode ser só uma demora. Se não aparecer, peça de novo.",
      ),
    ).toBeVisible();
    await expectClean(page);

    const reads = calls.filter((call) => call === "GET /company").length;
    await page.getByRole("button", { name: "Atualizar" }).click();
    await expect.poll(() => calls.filter((call) => call === "GET /company").length).toBeGreaterThan(reads);

    await page.getByRole("button", { name: "Pedir de novo" }).click();
    await expect(page.getByRole("button", { name: "Receber código" })).toBeVisible();
  });

  test("shows the request another owner made first, with the API's message", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers, state } = activePurgeApi({
      "POST /company/purge": () => {
        state.company = { ...state.company, purge: SCHEDULED };
        return {
          status: 422,
          body: errorBody("purge_already_scheduled", "Já existe um pedido para apagar esta companhia."),
        };
      },
    });
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar");
    await waitForHydration(page);

    await page.getByRole("button", { name: "Receber código" }).click();

    await expect(page.getByText("Já existe um pedido para apagar esta companhia.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Pedido registrado" })).toBeVisible();
    await expect(page.getByText(`A companhia será apagada em ${PURGE_AT_TEXT}.`, { exact: true })).toBeVisible();
    await expectClean(page);
  });

  test("keeps the typed code and says the connection failed", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi();
    await mockApi(page, handlers);
    await failConfirmationConnection(page);
    await page.goto("/companhia/apagar?pedido=p1&canal=whatsapp");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();

    await page.keyboard.type("012345");

    await expect(page.getByRole("main").getByRole("alert")).toContainText(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toHaveValue("012345");
    await expect(page.getByRole("button", { name: "Confirmar pedido" })).toBeEnabled();
    await expectClean(page);
  });

  test("clears a wrong code, announces the message under the field, and keeps the focus on the first slot", { tag: "@visual" }, async ({
    page,
  }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi({
      "POST /auth/company-purge-confirmations": () => ({
        status: 422,
        body: errorBody(
          "invalid_code",
          "Código incorreto ou vencido. Confira os números ou peça um novo código.",
        ),
      }),
    });
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar?pedido=p1&canal=whatsapp");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();

    await page.keyboard.type("111111");

    const code = page.getByRole("textbox", { name: "Código de 6 dígitos" });
    await expect(code).toHaveAccessibleDescription(
      /Código incorreto ou vencido\. Confira os números ou peça um novo código\./,
    );
    await expect(code).toHaveValue("");
    await expect(code).toBeFocused();
    await expectClean(page);
  });

  test("shows the API's message in a toast when the server fails, keeping the code", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi({
      "POST /auth/company-purge-confirmations": () => ({
        status: 500,
        body: errorBody("internal", "Erro interno. Tente novamente."),
      }),
    });
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar?pedido=p1&canal=whatsapp");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();

    await page.keyboard.type("012345");

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toHaveValue("012345");
  });

  test("shows the company that could not be read with the API's message and a retry", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    let fail = true;
    const { handlers, state } = activePurgeApi({
      "GET /company": () =>
        fail
          ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
          : { status: 200, body: { data: state.company } },
    });
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar");

    await expect(page.getByRole("main").getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    await expect(page.getByRole("heading", { level: 1, name: "Apagar a companhia" })).toBeVisible();
    fail = false;
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByRole("button", { name: "Receber código" })).toBeVisible();
  });
});

test.describe("Apagar os dados de uma companhia removida, states", () => {
  test("shows the file being prepared with the link to the exported data and nothing to cancel", { tag: "@visual" }, async ({
    page,
  }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = removedPurgeApi([
      removedCompany({ purge: { ...SCHEDULED, status: "exporting" } }),
    ]);
    await mockApi(page, handlers);

    await page.goto("/companhias/removidas/r1/apagar");

    await expect(page.getByText("Preparando o arquivo")).toBeVisible();
    await expect(page.getByRole("link", { name: "Dados exportados" })).toHaveAttribute(
      "href",
      "/companhias/exportacoes",
    );
    await expect(page.getByRole("button", { name: "Cancelar o pedido" })).toHaveCount(0);
    await expectClean(page);
  });

  test("keeps the dialog open with the API's message when the export began, and the page then shows the file being prepared", { tag: "@visual" }, async ({
    page,
  }) => {
    await storeActiveCompany(page, "c1");
    const { handlers, state } = removedPurgeApi([removedCompany({ purge: SCHEDULED })], {
      "POST /companies/*/purge/cancel": () => {
        state.rows = state.rows.map((row) => ({ ...row, purge: { ...SCHEDULED, status: "exporting" as const } }));
        return {
          status: 422,
          body: errorBody(
            "purge_not_cancelable",
            "A exportação da companhia já começou e o pedido não pode mais ser cancelado.",
          ),
        };
      },
    });
    await mockApi(page, handlers);
    await page.goto("/companhias/removidas/r1/apagar");
    await waitForHydration(page);

    await page.getByRole("button", { name: "Cancelar o pedido" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Cancelar o pedido para apagar Fazenda Santa Luzia?" });
    await dialog.getByRole("button", { name: "Cancelar pedido" }).click();

    await expect(dialog.getByRole("alert")).toContainText(
      "A exportação da companhia já começou e o pedido não pode mais ser cancelado.",
    );
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Voltar" }).click();

    await expect(dialog).toBeHidden();
    await expect(page.getByText("Preparando o arquivo")).toBeVisible();
    await expect(page.getByRole("button", { name: "Cancelar o pedido" })).toHaveCount(0);
  });

  test("shows not found for a company that is not among the user's removed ones", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = removedPurgeApi([]);
    await mockApi(page, handlers);

    await page.goto("/companhias/removidas/nao-existe/apagar");

    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para companhias removidas" })).toHaveAttribute(
      "href",
      "/companhias/removidas",
    );
    await expectClean(page);
  });

  test("opens without an active company, in the bare layout, with no way back to a company", { tag: "@visual" }, async ({ page }) => {
    const { handlers } = removedPurgeApi();
    await mockApi(page, handlers);

    await page.goto("/companhias/removidas/r1/apagar");

    await expect(page.getByRole("heading", { level: 1, name: "Apagar os dados de Fazenda Santa Luzia" })).toBeVisible();
    await expect(page.getByRole("link", { name: /Voltar para/ })).toHaveCount(0);
    await expect(page.getByRole("navigation", { name: "Menu principal" })).toHaveCount(0);
    await expectClean(page);
  });
});

test.describe("Companhias removidas, states", () => {
  test("wraps a very long name and a file being prepared without sideways scroll", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const longName = `Fazenda${"SantaLuziaDoOeste".repeat(6)}`;
    const { handlers } = removedPurgeApi([
      removedCompany({ name: longName }),
      removedCompany({ id: "r2", name: "Cerealista Antiga", document: "98765432000198", kind: "grain_merchant", purge: { ...SCHEDULED, status: "exporting" } }),
    ]);
    await mockApi(page, handlers);

    await page.goto("/companhias/removidas");

    await expect(page.getByText("2 companhias")).toBeVisible();
    await expect(page.getByText("Preparando o arquivo")).toBeVisible();
    await expectClean(page);
  });

  test("shows the API's message with a retry when the list fails", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    let fail = true;
    const { handlers, state } = removedPurgeApi([removedCompany()], {
      "GET /companies": (request) => {
        if (new URL(request.url()).searchParams.get("removed") !== "true") {
          return { status: 200, body: { data: [aCompany({ id: "c1" })], meta: { page: 1, per_page: 100, total: 1 } } };
        }
        return fail
          ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
          : { status: 200, body: { data: state.rows, meta: { page: 1, per_page: 100, total: state.rows.length } } };
      },
    });
    await mockApi(page, handlers);

    await page.goto("/companhias/removidas");

    await expect(page.getByRole("main").getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 15_000 });
    await expectClean(page);
    fail = false;
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByText("1 companhia", { exact: true })).toBeVisible();
  });

  test("goes back to the companies from the empty list and from the trail", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = removedPurgeApi([]);
    await mockApi(page, handlers);

    await page.goto("/companhias/removidas");

    await expect(page.getByRole("heading", { name: "Nenhuma companhia removida" })).toBeVisible();
    await expect(
      page.getByText("As companhias que você remover aparecem aqui, caso você queira apagar os dados delas."),
    ).toBeVisible();
    await page.getByRole("link", { name: "Voltar às companhias" }).click();
    await expect(page).toHaveURL(/\/companhias$/);
  });
});
