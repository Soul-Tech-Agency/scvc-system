import { expect, test } from "@playwright/test";

import { aUser, errorBody } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { tabTo } from "./support/keyboard";
import { horizontalOverflow, mockApi, owner, signedIn, signedOut, storeActiveCompany, type Handlers } from "./support/mock-api";

const ID = "01960000-0000-7000-8000-00000000bb01";
const PAGE = `/assistente/aprovar?c=${ID}`;
const ME = aUser({ name: "Ana Souza" });

function confirmation(state = "awaiting") {
  return {
    id: ID,
    company_name: "Cerealista Boa Safra",
    client_name: "Claude",
    created_at: "2099-11-04T12:00:00Z",
    expires_at: "2099-11-04T12:10:00Z",
    state,
    summary: [
      [
        "Emitir nota fiscal da venda 123, para Maria Silva (CPF 123.456.789-09)",
        "Ambiente: produção",
        "Total: R$ 1.250,00 em itens com descrições muito longas para conferir a quebra de linha em telas estreitas",
      ],
      ["Segundo item da confirmação"],
    ],
  };
}

function api(overrides: Handlers = {}, state = "awaiting"): Handlers {
  return {
    ...signedIn({ user: ME }),
    "GET /assistant/confirmations/*": () => ({ status: 200, body: { data: confirmation(state) } }),
    "POST /assistant/confirmations/*/approve": () => ({ status: 200, body: { data: confirmation("approved") } }),
    "POST /assistant/confirmations/*/refuse": () => ({ status: 200, body: { data: confirmation("refused") } }),
    ...overrides,
  };
}

test.describe("Aprovar pedido do assistente", () => {
  test("is accessible, focuses the heading, fits the screen and approves by keyboard", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, api());
    await page.goto(PAGE);
    const heading = page.getByRole("heading", { level: 1, name: "Aprovar pedido do assistente" });
    await expect(heading).toBeFocused();
    await expect(page).toHaveTitle("Aprovar pedido do assistente · SCVC Sistemas");
    await expect(page.getByText(/Esta nota é de produção/)).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await tabTo(page, page.getByRole("button", { name: "Aprovar" }));
    await page.keyboard.press("Enter");
    const result = page.getByRole("status").filter({ hasText: "Aprovado. Volte à conversa" });
    await expect(result).toBeFocused();
    expect(calls.filter((call) => call.startsWith("POST"))).toEqual([`POST /assistant/confirmations/${ID}/approve`]);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("refuses only after confirming", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, api());
    await page.goto(PAGE);
    await page.getByRole("button", { name: "Recusar" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Recusar este pedido?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(calls.filter((call) => call.startsWith("POST"))).toEqual([]);
    await dialog.getByRole("button", { name: "Recusar" }).click();
    await expect(page.getByText("Recusado. Nada foi enviado.")).toBeVisible();
    expect(calls.filter((call) => call.startsWith("POST"))).toEqual([`POST /assistant/confirmations/${ID}/refuse`]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  for (const [state, text] of [
    ["expired", "Este pedido expirou. Peça ao assistente uma nova prévia."],
    ["used", "Este pedido já foi decidido."],
    ["approved", "Aprovado. Volte à conversa e peça ao assistente para continuar."],
  ] as const) {
    test(`shows the ${state} state without buttons`, { tag: "@visual" }, async ({ page }) => {
      await storeActiveCompany(page, owner.id);
      await mockApi(page, api({}, state));
      await page.goto(PAGE);
      await expect(page.getByText(text)).toBeVisible();
      await expect(page.getByRole("button", { name: "Aprovar" })).toHaveCount(0);
      expect(await wcagViolations(page)).toEqual([]);
    });
  }

  test("shows not found for another member's confirmation", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      api({ "GET /assistant/confirmations/*": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }) }),
    );
    await page.goto(PAGE);
    await expect(page.getByText("Pedido não encontrado")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows an error with retry", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    let failing = true;
    await mockApi(
      page,
      api({
        "GET /assistant/confirmations/*": () =>
          failing
            ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
            : { status: 200, body: { data: confirmation() } },
      }),
    );
    await page.goto(PAGE);
    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible();
    failing = false;
    await page.getByRole("button", { name: /Tentar/ }).click();
    await expect(page.getByRole("button", { name: "Aprovar" })).toBeVisible();
  });

  test("sends a signed-out visitor to sign in, keeping the return path", async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto(PAGE);
    await page.waitForURL(/\/entrar/);
    expect(decodeURIComponent(new URL(page.url()).search)).toContain(`/assistente/aprovar?c=${ID}`);
  });
});
