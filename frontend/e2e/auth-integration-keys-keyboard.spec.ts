import { expect, test, type Page } from "@playwright/test";

import { KEY_CATALOG, SCALE_KEY_SECRET } from "@/features/auth/test/integration-key-factories";
import { anIntegrationKey, pageOf } from "@/test/factories";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { skipToContent, tabTo } from "./support/keyboard";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const scale = anIntegrationKey();

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /permissions": () => ({ status: 200, body: { data: KEY_CATALOG } }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([scale]) }),
    "GET /integration-keys/*": () => ({ status: 200, body: { data: scale } }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers(extra));
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

test.describe("Chaves de integração with the keyboard only", () => {
  test("creates a key and finishes from the first Tab to the last Enter", async ({ page, context }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    let sent: unknown = null;
    await open(page, "/chaves-de-integracao/nova", {
      "POST /integration-keys": (request) => {
        sent = request.postDataJSON();
        return { status: 201, body: { data: scale, key: SCALE_KEY_SECRET } };
      },
    });

    await expect(page.getByRole("textbox", { name: "Nome da chave" })).toBeFocused();
    await page.keyboard.type("Automação da balança");
    const permission = page.getByRole("checkbox", { name: "Criar Tickets" });
    await tabTo(page, permission, 80);
    await page.keyboard.press("Space");
    await expect(permission).toBeChecked();
    await tabTo(page, page.getByRole("button", { name: "Criar chave" }), 80);
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("dialog", { name: "Chave criada" });
    await expect(dialog.getByRole("button", { name: "Copiar chave" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Copiar chave" })).toBeFocused();

    await page.keyboard.press("Enter");
    await expect(dialog.getByRole("button", { name: "Chave copiada" })).toBeFocused();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(SCALE_KEY_SECRET);

    await page.keyboard.press("Tab");
    const saved = dialog.getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" });
    await expect(saved).toBeFocused();
    await expect(dialog.getByRole("button", { name: "Concluir" })).toBeDisabled();
    await page.keyboard.press("Space");
    await expect(saved).toBeChecked();
    const done = dialog.getByRole("button", { name: "Concluir" });
    await expect(done).toBeEnabled();
    await page.keyboard.press("Tab");
    await expect(done).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
    await expect(page.getByText("Chave criada.")).toBeVisible();
    expect(sent).toEqual({ name: "Automação da balança", permissions: ["ticket:create"] });
  });

  test("keeps the focus inside the key dialog and lets the key be selected whole", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/chaves-de-integracao/nova", {
      "POST /integration-keys": () => ({ status: 201, body: { data: scale, key: SCALE_KEY_SECRET } }),
    });

    await page.getByRole("textbox", { name: "Nome da chave" }).fill("Automação da balança");
    await page.getByRole("checkbox", { name: "Ver Tickets" }).click();
    await page.getByRole("button", { name: "Criar chave" }).click();
    const dialog = page.getByRole("dialog", { name: "Chave criada" });
    await expect(dialog.getByRole("button", { name: "Copiar chave" })).toBeFocused();

    await page.keyboard.press("Shift+Tab");
    const block = dialog.getByRole("textbox", { name: "Chave de integração" });
    await expect(block).toBeFocused();
    await page.keyboard.press("ControlOrMeta+A");
    expect(
      await block.evaluate((element) =>
        element instanceof HTMLTextAreaElement ? element.selectionEnd - element.selectionStart : -1,
      ),
    ).toBe(SCALE_KEY_SECRET.length);
    await page.keyboard.type("x");
    await expect(block).toHaveValue(SCALE_KEY_SECRET);

    for (let stop = 0; stop < 8; stop += 1) {
      await page.keyboard.press("Tab");
      expect(await dialog.evaluate((element) => element.contains(document.activeElement))).toBe(true);
    }
    for (let stop = 0; stop < 8; stop += 1) {
      await page.keyboard.press("Shift+Tab");
      expect(await dialog.evaluate((element) => element.contains(document.activeElement))).toBe(true);
    }
    expect(await focusIndicatorProblems(page, 4)).toEqual([]);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("revokes from the list menu: Escape gives the focus back, Enter confirms", async ({ page }) => {
    test.slow();
    let revoked = false;
    await open(page, "/chaves-de-integracao", {
      "GET /integration-keys": () => ({ status: 200, body: pageOf(revoked ? [] : [scale]) }),
      "DELETE /integration-keys/*": () => {
        revoked = true;
        return { status: 200, body: { data: { ...scale, revoked_at: "2026-10-15T12:00:00Z" } } };
      },
    });

    const actions = page.getByRole("button", { name: "Ações de Automação da balança" });
    await tabTo(page, actions, 80);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Editar" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Revogar" })).toBeFocused();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: "Revogar a chave Automação da balança?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(actions).toBeFocused();
    expect(revoked).toBe(false);

    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Editar" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Revogar" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Revogar" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Chave revogada.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Automação da balança" })).toHaveCount(0);
    await expect(page.getByRole("heading", { level: 1, name: "Chaves de integração" })).toBeFocused();
  });

  test("edits a key's permissions and saves with the keyboard only", async ({ page }) => {
    test.slow();
    let sent: unknown = null;
    await open(page, `/chaves-de-integracao/${scale.id}`, {
      "PATCH /integration-keys/*": (request) => {
        sent = request.postDataJSON();
        return { status: 200, body: { data: scale } };
      },
    });

    const permission = page.getByRole("checkbox", { name: "Editar Tickets" });
    await skipToContent(page);
    await tabTo(page, permission, 80);
    await page.keyboard.press("Space");
    await expect(permission).toBeChecked();
    await tabTo(page, page.getByRole("button", { name: "Salvar" }), 80);
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(sent).toEqual({
      permissions: ["ticket:read", "ticket:create", "ticket:update"],
      current_name: scale.name,
      current_permissions: scale.permissions,
    });
  });

  test("shows a visible focus on the list and on the edit page", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/chaves-de-integracao");
    await expect(page.getByRole("link", { name: scale.name })).toBeVisible();
    expect(await focusIndicatorProblems(page, 10)).toEqual([]);

    await page.goto(`/chaves-de-integracao/${scale.id}`);
    await waitForHydration(page);
    await expect(page.getByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();
    expect(await focusIndicatorProblems(page, 20)).toEqual([]);
  });

  test("asks before discarding when Cancelar is chosen with the keyboard after a change", async ({ page }) => {
    await open(page, `/chaves-de-integracao/${scale.id}`);

    await page.getByRole("textbox", { name: "Nome da chave" }).fill("Outro nome");
    const cancel = page.getByRole("button", { name: "Cancelar" });
    await tabTo(page, cancel, 80);
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(cancel).toBeFocused();
    await expect(page.getByRole("textbox", { name: "Nome da chave" })).toHaveValue("Outro nome");
  });
});
