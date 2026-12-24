import { expect, test, type Page } from "@playwright/test";

import { aCompany, aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany } from "./support/mock-api";

const ADDRESS = "https://mcp.example.com/mcp";
const NAME = "Cerealista Boa Safra Comércio de Grãos";

function connection(companyId: string) {
  return {
    id: "01960000-0000-7000-8000-0000000000e1",
    client_name: "Claude",
    user_id: aUser().id,
    created_at: "2026-10-10T13:00:00Z",
    last_used_at: null,
    revoked_at: null,
    companies: [
      {
        row_id: "01960000-0000-7000-8000-0000000000f1",
        company_id: companyId,
        company_name: NAME,
        scope: "read",
        added_at: "2026-10-10T13:00:00Z",
        last_used_at: null,
        removed_at: null,
        removed_reason: null,
      },
    ],
  };
}

async function enter(
  page: Page,
  {
    enabled = true,
    connected = false,
    role = "owner",
    permissions = ["partner:read"],
    address = ADDRESS,
  }: {
    enabled?: boolean;
    connected?: boolean;
    role?: "owner" | "restricted";
    permissions?: string[];
    address?: string | null;
  } = {},
) {
  const company = aCompany({
    id: "c1",
    name: NAME,
    assistant_enabled: enabled,
    membership: { member_id: "m1", role, permissions, effective_permissions: permissions },
  });
  await storeActiveCompany(page, "c1");
  await mockApi(page, {
    ...signedIn({ companies: [company] }),
    "GET /assistant-connections": () => ({
      status: 200,
      body: { ...pageOf(connected ? [connection("c1")] : []), connector_url: address },
    }),
    "GET /harvests": () => ({ status: 200, body: pageOf([]) }),
  });
  await page.goto("/companhia");
  await waitForHydration(page);
  await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
}

const header = (page: Page) => page.getByRole("banner");

test.describe("Abrir o Claude", () => {
  test("a connected member opens Claude in another tab with one click", { tag: "@visual" }, async ({ page, context }) => {
    await context.route("https://claude.ai/**", (route) => route.fulfill({ body: "Claude" }));
    const read = page.waitForResponse((response) => response.url().includes("/assistant-connections"));
    await enter(page, { connected: true });
    await read;

    const link = header(page).getByRole("link", { name: "Abrir o Claude (abre em outra aba)" });
    await expect(link).toBeInViewport({ ratio: 1 });
    expect(await horizontalOverflow(page)).toBe(0);
    const popup = context.waitForEvent("page");
    await link.click();
    const opened = await popup;
    await opened.waitForLoadState();
    expect(opened.url()).toBe("https://claude.ai/");
    await expect(page).toHaveURL(/\/companhia$/);
  });

  test("a member who is not connected sees how to connect", { tag: "@visual" }, async ({ page }) => {
    await enter(page, { role: "restricted" });

    const button = header(page).getByRole("button", { name: "Abrir o Claude" });
    await button.click();
    const dialog = page.getByRole("dialog", { name: "Conecte o Claude antes" });
    await expect(dialog).toBeVisible();
    expect(await horizontalOverflow(page)).toBe(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.keyboard.press("Escape");
    await expect(button).toBeFocused();

    await button.click();
    await dialog.getByRole("link", { name: "Ver assistentes conectados" }).click();
    await expect(page).toHaveURL(/\/assistentes$/);
    await expect(dialog).toBeHidden();
    await expect(page.getByText(ADDRESS)).toBeVisible();
    await expect(page.getByRole("button", { name: "Copiar endereço do conector" })).toBeVisible();
    expect(await horizontalOverflow(page)).toBe(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("copies the connector's address from the step", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await enter(page, { role: "restricted" });
    await header(page).getByRole("button", { name: "Abrir o Claude" }).click();

    const dialog = page.getByRole("dialog", { name: "Conecte o Claude antes" });
    await dialog.getByRole("button", { name: "Copiar endereço do conector" }).click();
    await expect(dialog.getByText("Copiado")).toBeVisible();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(ADDRESS);
  });

  test("without an address, the step says whom to ask", async ({ page }) => {
    await enter(page, { role: "restricted", address: null });
    await header(page).getByRole("button", { name: "Abrir o Claude" }).click();

    const dialog = page.getByRole("dialog", { name: "Conecte o Claude antes" });
    await expect(dialog.getByText(/peça a quem cuida do sistema/)).toBeVisible();
    await expect(dialog.getByRole("button", { name: /Copiar/ })).toHaveCount(0);
  });

  test("with the assistant disabled, the owner sees how to enable it", { tag: "@visual" }, async ({ page }) => {
    await enter(page, { enabled: false });

    await header(page).getByRole("button", { name: "Abrir o Claude" }).click();
    const dialog = page.getByRole("dialog", { name: "O assistente está desativado" });
    await expect(dialog.getByRole("link", { name: "Ativar em Dados da companhia" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("with the assistant disabled, a member who is not the owner sees no button", async ({ page }) => {
    await enter(page, { enabled: false, role: "restricted" });

    await expect(header(page).getByRole("button", { name: "Abrir ou fechar o menu" })).toBeVisible();
    await expect(header(page).getByText("Abrir o Claude")).toHaveCount(0);
  });

  test("an employee without any permission sees no button", async ({ page }) => {
    await enter(page, { connected: true, role: "restricted", permissions: [] });

    await expect(header(page).getByRole("button", { name: "Abrir ou fechar o menu" })).toBeVisible();
    await expect(header(page).getByText("Abrir o Claude")).toHaveCount(0);
  });
});
