import { expect, test } from "@playwright/test";

import { KEY_CATALOG, SCALE_KEY_SECRET } from "@/features/auth/test/integration-key-factories";
import { anIntegrationKey, errorBody, pageOf } from "@/test/factories";

import { wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const scale = anIntegrationKey();
const reader = anIntegrationKey({
  id: "01960000-0000-7000-8000-0000000000f2",
  name: "Leitor do pátio",
  last_four: "9fk3",
  permissions: ["ticket:read"],
  created_at: "2026-10-02T15:00:00Z",
});

function keysApi(overrides: Handlers = {}): Handlers {
  let keys = [scale, reader];
  return {
    ...signedIn(),
    "GET /permissions": () => ({ status: 200, body: { data: KEY_CATALOG } }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf(keys) }),
    "GET /integration-keys/*": (_request, [id]) => {
      const key = keys.find((each) => each.id === id);
      return key
        ? { status: 200, body: { data: key } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") };
    },
    "POST /integration-keys": () => {
      keys = [scale, ...keys.filter((each) => each.id !== scale.id)];
      return { status: 201, body: { data: scale, key: SCALE_KEY_SECRET } };
    },
    "PATCH /integration-keys/*": () => ({ status: 200, body: { data: scale } }),
    "DELETE /integration-keys/*": (_request, [id]) => {
      const revoked = keys.find((each) => each.id === id) ?? scale;
      keys = keys.filter((each) => each.id !== id);
      return { status: 200, body: { data: { ...revoked, revoked_at: "2026-10-15T12:00:00Z" } } };
    },
    ...overrides,
  };
}

test.describe("Chaves de integração", () => {
  test("lists the keys accessibly and revokes one after confirming", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, keysApi());
    await page.goto("/chaves-de-integracao");

    await expect(page).toHaveTitle("Chaves de integração · SCVC Sistemas");
    await expect(
      page.getByRole("heading", { level: 1, name: "Chaves de integração" }),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: "Automação da balança" }).first()).toBeVisible();
    await expect(page.getByText("••••zA1b").first()).toBeVisible();
    await expect(page.getByText("2 permissões").first()).toBeVisible();
    expect(calls).toContain("GET /integration-keys");
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await page.getByRole("button", { name: "Ações de Automação da balança" }).click();
    await expect(page.getByRole("menuitem", { name: "Revogar" })).toBeVisible();
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.getByRole("menuitem", { name: "Revogar" }).click();

    const dialog = page.getByRole("alertdialog", { name: "Revogar a chave Automação da balança?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Revogar" }).click();

    await expect(page.getByText("Chave revogada.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Automação da balança" })).toHaveCount(0);
    await expect(
      page.getByRole("heading", { level: 1, name: "Chaves de integração" }),
    ).toBeFocused();
    expect(calls).toContain(`DELETE /integration-keys/${scale.id}`);
  });

  test("creates a key and shows it once in a dialog that closes only after it was saved", { tag: "@visual" }, async ({
    page,
    context,
  }) => {
    await context.grantPermissions(["clipboard-read", "clipboard-write"]);
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, keysApi());
    await page.goto("/chaves-de-integracao/nova");

    await expect(page).toHaveTitle("Nova chave · SCVC Sistemas");
    const name = page.getByRole("textbox", { name: "Nome da chave" });
    await expect(name).toBeVisible();
    await expect(page.getByRole("checkbox", { name: "Criar Tickets" })).toBeVisible();
    await expect(page.getByText("Chaves de integração não podem gerenciar outras chaves.")).toBeVisible();
    await expect(page.getByRole("checkbox", { name: /Chaves de integração/ })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await name.fill("Automação da balança");
    await page.getByRole("checkbox", { name: "Criar Tickets" }).click();
    await page.getByRole("button", { name: "Criar chave" }).click();

    const dialog = page.getByRole("dialog", { name: "Chave criada" });
    await expect(dialog).toBeVisible();
    const block = dialog.getByRole("textbox", { name: "Chave de integração" });
    await expect(block).toHaveValue(SCALE_KEY_SECRET);
    expect(await block.evaluate((element) => element.scrollHeight - element.clientHeight)).toBeLessThanOrEqual(0);
    await expect(dialog.getByRole("button", { name: "Copiar chave" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(page.url()).not.toContain("q8ZkR2w1");

    await page.keyboard.press("Escape");
    await expect(dialog).toBeVisible();
    await page.mouse.click(5, 5);
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Concluir" })).toBeDisabled();

    await dialog.getByRole("button", { name: "Copiar chave" }).click();
    await expect(dialog.getByRole("button", { name: "Chave copiada" })).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Copiar chave" })).toBeVisible({ timeout: 5_000 });
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(SCALE_KEY_SECRET);
    await dialog.getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }).click();
    await dialog.getByRole("button", { name: "Concluir" }).click();

    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
    await expect(page.getByText("Chave criada.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    expect(await page.content()).not.toContain("q8ZkR2w1");
    expect(
      await page.evaluate(() => JSON.stringify({ ...window.localStorage, ...window.sessionStorage })),
    ).not.toContain("q8ZkR2w1");
    expect(calls).toContain("POST /integration-keys");
  });

  test("puts a repeated name under the name field", { tag: "@visual" }, async ({ page }) => {
    const message = "Já existe uma chave de integração com este nome nesta companhia.";
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      keysApi({
        "POST /integration-keys": () => ({
          status: 409,
          body: errorBody("integration_key_name_in_use", message),
        }),
      }),
    );
    await page.goto("/chaves-de-integracao/nova");

    await waitForHydration(page);
    const name = page.getByRole("textbox", { name: "Nome da chave" });
    await name.fill("Automação da balança");
    await page.getByRole("checkbox", { name: "Ver Tickets" }).click();
    await page.getByRole("button", { name: "Criar chave" }).click();

    await expect(page.getByText(message)).toBeVisible();
    await expect(name).toBeFocused();
    await expect(name).toHaveAttribute("aria-invalid", "true");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("edits a key's permissions", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, keysApi());
    await page.goto(`/chaves-de-integracao/${scale.id}`);

    await expect(
      page.getByRole("heading", { level: 1, name: "Automação da balança" }),
    ).toBeVisible();
    await expect(page).toHaveTitle("Automação da balança · SCVC Sistemas");
    await expect(page.getByRole("checkbox", { name: "Criar Tickets" })).toBeChecked();
    await expect(page.getByRole("button", { name: "Revogar chave" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await page.getByRole("checkbox", { name: "Editar Tickets" }).click();
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
    await expect(page.getByText("Alterações salvas.")).toBeVisible();
    expect(calls).toContain(`PATCH /integration-keys/${scale.id}`);
  });

  test("revokes a key from its page and goes back to the list", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, keysApi());
    await page.goto(`/chaves-de-integracao/${scale.id}`);

    await waitForHydration(page);
    await page.getByRole("button", { name: "Revogar chave" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Revogar a chave Automação da balança?" });
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Revogar" }).click();

    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
    await expect(page.getByText("Chave revogada.")).toBeVisible();
    await expect(page.getByRole("link", { name: "Automação da balança" })).toHaveCount(0);
    expect(calls).toContain(`DELETE /integration-keys/${scale.id}`);
  });
});
