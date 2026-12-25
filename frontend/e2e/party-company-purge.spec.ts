import { expect, test, type Page } from "@playwright/test";

import { aCompany, aUser, errorBody } from "@/test/factories";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const SCHEDULED = {
  status: "scheduled" as const,
  purge_at: "2099-01-10T12:00:00Z",
  requested_by: "u1",
  requested_by_name: "Lauro Tavares",
};

function aRequest(id: string, status: "awaiting_code" | "canceled" = "awaiting_code") {
  return {
    id,
    company_id: "c1",
    requested_by: "u1",
    channel: "whatsapp",
    status,
    purge_at: null,
    canceled_by: status === "canceled" ? "u1" : null,
    created_at: "2099-01-09T12:00:00Z",
  };
}

function purgeApi(overrides: Handlers = {}, { scheduled = false } = {}) {
  const state = { company: aCompany({ id: "c1", purge: scheduled ? SCHEDULED : null }) };
  const handlers: Handlers = {
    ...signedIn({ companies: [state.company] }),
    "GET /me": () => ({ status: 200, body: { data: aUser() } }),
    "GET /company": () => ({ status: 200, body: { data: state.company } }),
    "POST /company/purge": () => ({ status: 202, body: { data: aRequest("p1") } }),
    "POST /auth/company-purge-confirmations": () => {
      state.company = { ...state.company, purge: SCHEDULED };
      return { status: 200, body: { data: { purge_request_id: "p1" } } };
    },
    "POST /company/purge/cancel": () => {
      state.company = { ...state.company, purge: null };
      return { status: 200, body: { data: aRequest("p1", "canceled") } };
    },
    ...overrides,
  };
  return { handlers, state };
}

async function openPurge(page: Page) {
  await page.goto("/companhia/apagar");
  await waitForHydration(page);
  await expect(page.getByRole("button", { name: "Receber código" })).toBeVisible();
}

test.describe("Apagar a companhia", () => {
  test("asks, confirms with a code, and shows the request scheduled, with the shell's banner", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = purgeApi();
    const calls = await mockApi(page, handlers);

    await page.goto("/companhia");
    await waitForHydration(page);
    await page.getByRole("link", { name: "Apagar a companhia" }).click();
    await expect(page).toHaveURL(/\/companhia\/apagar$/);
    await expect(page.getByRole("heading", { level: 1, name: "Apagar a companhia" })).toBeVisible();
    await expect(page).toHaveTitle("Apagar a companhia · SCVC Sistemas");
    await expect(page.getByRole("radio", { name: "WhatsApp" })).toBeChecked();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Receber código" }).click();
    const code = page.getByRole("textbox", { name: "Código de 6 dígitos" });
    await expect(code).toBeFocused();
    await expect(page).toHaveURL(/pedido=p1/);
    await expect(page.getByRole("heading", { level: 2, name: "Confirme o pedido" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.keyboard.type("012345");

    await expect(page.getByText("Pedido registrado. A companhia será apagada em 10/01/2099 às 09:00.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Pedido registrado" })).toBeFocused();
    await expect(page.getByRole("note").filter({ hasText: "Pedido registrado" })).toContainText(
      "Pedido por Lauro Tavares.",
    );
    await expect(
      page.getByRole("status").filter({ hasText: "Esta companhia será apagada em 10/01/2099 às 09:00." }),
    ).toBeVisible();
    expect(calls).toContain("POST /auth/company-purge-confirmations");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("goes back to the choice keeping it, and stays on the code step after a reload", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = purgeApi();
    await mockApi(page, handlers);
    await openPurge(page);

    await page.getByRole("radio", { name: "E-mail" }).check();
    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByText(/Enviamos um código de 6 dígitos para l•••@fazenda\.com\.br\./)).toBeVisible();

    await expect(page).toHaveURL(/pedido=p1/);
    await page.reload();
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 2, name: "Confirme o pedido" })).toBeVisible();
    await expect(page.getByText(/para l•••@fazenda\.com\.br\./)).toBeVisible();

    await page.getByRole("button", { name: "Receber em outro lugar" }).click();
    await expect(page.getByRole("radio", { name: "E-mail" })).toBeChecked();
    await expect(page.getByRole("radio", { name: "E-mail" })).toBeFocused();
  });

  test("keeps too many attempts in the code step's alert", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = purgeApi({
      "POST /auth/company-purge-confirmations": () => ({
        status: 429,
        body: errorBody("too_many_attempts", "Muitas tentativas. Tente de novo mais tarde."),
      }),
    });
    await mockApi(page, handlers);
    await openPurge(page);

    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();
    await page.keyboard.type("012345");

    await expect(page.getByRole("main").getByRole("alert")).toContainText(
      "Muitas tentativas. Tente de novo mais tarde.",
    );
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the rate limit of the request in an alert", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = purgeApi({
      "POST /company/purge": () => ({
        status: 429,
        body: errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto."),
      }),
    });
    await mockApi(page, handlers);
    await openPurge(page);

    await page.getByRole("button", { name: "Receber código" }).click();

    await expect(page.getByRole("main").getByRole("alert")).toContainText(
      "Muitas tentativas. Aguarde um minuto.",
    );
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("cancels a scheduled request from the page and returns to the explanation", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = purgeApi({}, { scheduled: true });
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar");
    await waitForHydration(page);

    await expect(page.getByRole("heading", { level: 2, name: "Pedido registrado" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Cancelar o pedido", exact: true }).click();
    const dialog = page.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Cancelar pedido" }).click();

    await expect(page.getByText("Pedido cancelado.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Receber código" })).toBeVisible();
    await expect(page.getByText(/Esta companhia será apagada/)).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 1, name: "Apagar a companhia" })).toBeFocused();
  });

  test("shows no permission to a member who is not an owner", { tag: "@visual" }, async ({ page }) => {
    const member = aCompany({
      id: "c1",
      membership: { member_id: "m2", role: "restricted", permissions: ["company:update"], effective_permissions: ["company:update"] },
    });
    await storeActiveCompany(page, "c1");
    await mockApi(page, signedIn({ companies: [member] }));

    await page.goto("/companhia/apagar");

    await expect(page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows a visible focus on every stop of the first step", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = purgeApi();
    await mockApi(page, handlers);
    await openPurge(page);

    expect(await focusIndicatorProblems(page, 12)).toEqual([]);
  });
});
