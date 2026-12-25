import { expect, test, type Page } from "@playwright/test";

import { aCompany, aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const PURGE_AT = "2099-01-10T12:00:00Z";
const SCHEDULED = {
  status: "scheduled" as const,
  purge_at: PURGE_AT,
  requested_by: "u1",
  requested_by_name: "Lauro Tavares",
};

const santaLuzia = aCompany({
  id: "r1",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  document: "52998224725",
  deleted_at: "2026-10-10T12:00:00Z",
});
const antiga = aCompany({
  id: "r2",
  name: "Cerealista Antiga",
  document: "98765432000198",
  deleted_at: "2026-09-02T12:00:00Z",
  purge: SCHEDULED,
});

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

function removedApi(rows = [santaLuzia, antiga], overrides: Handlers = {}) {
  const state = { rows };
  const handlers: Handlers = {
    ...signedIn(),
    "GET /me": () => ({ status: 200, body: { data: aUser() } }),
    "GET /companies": (request) =>
      new URL(request.url()).searchParams.get("removed") === "true"
        ? { status: 200, body: pageOf(state.rows) }
        : { status: 200, body: pageOf([owner]) },
    "POST /companies/*/purge": (_request, [id]) => ({
      status: 202,
      body: {
        data: {
          id: "p9",
          company_id: id,
          requested_by: "u1",
          channel: "whatsapp",
          status: "awaiting_code",
          purge_at: null,
          canceled_by: null,
          created_at: "2099-01-09T12:00:00Z",
        },
      },
    }),
    "POST /auth/company-purge-confirmations": () => {
      state.rows = state.rows.map((row) =>
        row.id === "r1" ? { ...row, purge: SCHEDULED } : row,
      );
      return { status: 200, body: { data: { purge_request_id: "p9" } } };
    },
    "POST /companies/*/purge/cancel": (_request, [id]) => {
      state.rows = state.rows.map((row) => (row.id === id ? { ...row, purge: null } : row));
      return {
        status: 200,
        body: {
          data: {
            id: "p2",
            company_id: id,
            requested_by: "u1",
            channel: "whatsapp",
            status: "canceled",
            purge_at: PURGE_AT,
            canceled_by: "u1",
            created_at: "2099-01-09T12:00:00Z",
          },
        },
      };
    },
    ...overrides,
  };
  return { handlers, state };
}

test.describe("Companhias removidas", () => {
  test("lists the removed companies in the bare shell, with the way back to the active company", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers } = removedApi();
    await mockApi(page, handlers);

    await page.goto("/companhias/removidas");

    await expect(page.getByRole("heading", { level: 1, name: "Companhias removidas" })).toBeVisible();
    await expect(page).toHaveTitle("Companhias removidas · SCVC Sistemas");
    await expect(page.getByText("2 companhias")).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para Cerealista Boa Safra" })).toBeVisible();
    await expect(page.getByText("Será apagada em 10/01/2099 09:00")).toBeVisible();
    await expect(page.getByRole("link", { name: "Apagar os dados de Fazenda Santa Luzia" })).toBeVisible();
    if (isPhone(page)) {
      await expect(page.getByRole("list", { name: "Lista de companhias removidas" })).toBeVisible();
    } else {
      await expect(page.getByRole("table", { name: "Lista de companhias removidas" })).toBeVisible();
    }
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("cancels a scheduled request from the row's menu", { tag: "@visual" }, async ({ page }) => {
    const { handlers } = removedApi();
    await mockApi(page, handlers);
    await page.goto("/companhias/removidas");
    await waitForHydration(page);

    await page.getByRole("button", { name: "Ações de Cerealista Antiga" }).click();
    await page.getByRole("menuitem", { name: "Cancelar o pedido" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Cancelar o pedido para apagar Cerealista Antiga?" });
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Cancelar pedido" }).click();

    await expect(page.getByText("Pedido cancelado.")).toBeVisible();
    await expect(page.getByText("Será apagada em 10/01/2099 09:00")).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 1, name: "Companhias removidas" })).toBeFocused();
  });

  test("asks to erase a removed company's data and shows the request scheduled", { tag: "@visual" }, async ({ page }) => {
    const { handlers } = removedApi();
    const calls = await mockApi(page, handlers);
    await page.goto("/companhias/removidas");
    await waitForHydration(page);

    await page.getByRole("link", { name: "Apagar os dados de Fazenda Santa Luzia" }).click();
    await expect(
      page.getByRole("heading", { level: 1, name: "Apagar os dados de Fazenda Santa Luzia" }),
    ).toBeVisible();
    await expect(page).toHaveTitle("Apagar os dados de Fazenda Santa Luzia · SCVC Sistemas");
    await expect(page.getByRole("button", { name: "Receber código" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();
    await page.keyboard.type("012345");

    await expect(page.getByRole("heading", { level: 2, name: "Pedido registrado" })).toBeVisible();
    await expect(page.getByText("A companhia será apagada em 10/01/2099 às 09:00.", { exact: true })).toBeVisible();
    expect(calls).toContain("POST /companies/r1/purge");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("explains the empty list", { tag: "@visual" }, async ({ page }) => {
    const { handlers } = removedApi([]);
    await mockApi(page, handlers);

    await page.goto("/companhias/removidas");

    await expect(page.getByRole("heading", { name: "Nenhuma companhia removida" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar às companhias" })).toHaveAttribute("href", "/companhias");
    expect(await wcagViolations(page)).toEqual([]);
  });
});
