import { expect, test } from "@playwright/test";

import { KEY_CATALOG } from "@/features/auth/test/integration-key-factories";
import { aCompany, anIntegrationKey, errorBody, pageOf } from "@/test/factories";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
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

const outsider = aCompany({
  id: "c6",
  name: "Cerealista Sem Acesso",
  membership: { member_id: "m6", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

const reader = aCompany({
  id: "c7",
  name: "Cerealista Leitura",
  membership: { member_id: "m9", role: "restricted", permissions: ["integration_key:read"], effective_permissions: ["integration_key:read"] },
});

const creator = aCompany({
  id: "c8",
  name: "Cerealista Automação",
  membership: {
    member_id: "m8",
    role: "restricted",
    permissions: ["integration_key:read", "integration_key:create", "ticket:read"], effective_permissions: ["integration_key:read", "integration_key:create", "ticket:read"],
  },
});

function keysApi(overrides: Handlers = {}, companies = [owner]): Handlers {
  return {
    ...signedIn({ companies }),
    "GET /permissions": () => ({ status: 200, body: { data: KEY_CATALOG } }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([scale]) }),
    "GET /integration-keys/*": (_request, [id]) =>
      id === scale.id
        ? { status: 200, body: { data: scale } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") },
    ...overrides,
  };
}

test.describe("Chaves de integração: states", () => {
  test("shows the forbidden state to who may not read the keys", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, outsider.id);
    const calls = await mockApi(page, keysApi({}, [outsider]));
    await page.goto("/chaves-de-integracao");

    await expect(
      page.getByRole("heading", { level: 1, name: "Sem permissão para ver esta página" }),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(calls).not.toContain("GET /integration-keys");
  });

  test("invites to create the first key", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      keysApi({ "GET /integration-keys": () => ({ status: 200, body: pageOf([]) }) }),
    );
    await page.goto("/chaves-de-integracao");

    await expect(page.getByText("Nenhuma chave de integração")).toBeVisible();
    await expect(page.getByRole("link", { name: "Criar chave" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows the API message with Tentar de novo and recovers in the same page", { tag: "@visual" }, async ({ page }) => {
    let attempts = 0;
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      keysApi({
        "GET /integration-keys": () => {
          attempts += 1;
          return attempts <= 3
            ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
            : { status: 200, body: pageOf([scale]) };
        },
      }),
    );
    await page.goto("/chaves-de-integracao");

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 10_000 });
    expect(await wcagViolations(page)).toEqual([]);
    await page.getByRole("button", { name: "Tentar de novo" }).click();

    await expect(page.getByRole("link", { name: "Automação da balança" }).first()).toBeVisible();
  });

  test("shows the not-found state for a key that does not exist or was revoked", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, keysApi());
    await page.goto("/chaves-de-integracao/00000000-0000-7000-8000-000000000000");

    await expect(
      page.getByRole("heading", { level: 1, name: "Registro não encontrado" }),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para chaves" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows a reader the list with Ver only and the key read-only", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, reader.id);
    await mockApi(page, keysApi({}, [reader]));
    await page.goto("/chaves-de-integracao");

    await expect(page.getByRole("link", { name: "Automação da balança" }).first()).toBeVisible();
    await expect(page.getByRole("link", { name: "Nova chave" })).toHaveCount(0);
    await waitForHydration(page);
    await page.getByRole("button", { name: "Ações de Automação da balança" }).first().click();
    await expect(page.getByRole("menuitem")).toHaveText(["Ver"]);
    await page.keyboard.press("Escape");

    await page.goto(`/chaves-de-integracao/${scale.id}`);
    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect(page.getByText("Tickets: Ver, Criar")).toBeVisible();
    await expect(page.getByRole("button", { name: "Salvar" })).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Revogar chave" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("lets a restricted creator give only the permissions they hold", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, creator.id);
    await mockApi(page, keysApi({}, [creator]));
    await page.goto("/chaves-de-integracao/nova");

    await expect(page.getByRole("checkbox", { name: "Ver Tickets" })).toBeEnabled();
    await expect(page.getByRole("checkbox", { name: "Criar Tickets" })).toBeDisabled();
    await expect(
      page.getByText("Você só pode liberar permissões que você mesmo tem.").last(),
    ).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the focus visible and inside the key dialog", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      keysApi({
        "POST /integration-keys": () => ({
          status: 201,
          body: { data: scale, key: `${scale.id}.q8ZkR2w1x9VbN3mP0aYtLcE7uJ5sHdG4iKoQrTfWzA1b` },
        }),
      }),
    );
    await page.goto("/chaves-de-integracao/nova");

    await waitForHydration(page);
    await expect(page.getByRole("checkbox", { name: "Ver Tickets" })).toBeVisible();
    expect(await focusIndicatorProblems(page, 6)).toEqual([]);
    await page.getByRole("textbox", { name: "Nome da chave" }).fill("Automação da balança");
    await page.getByRole("checkbox", { name: "Ver Tickets" }).click();
    await page.getByRole("button", { name: "Criar chave" }).click();

    const dialog = page.getByRole("dialog", { name: "Chave criada" });
    await expect(dialog.getByRole("button", { name: "Copiar chave" })).toBeFocused();
    expect(await focusIndicatorProblems(page, 6)).toEqual([]);
    for (let stop = 0; stop < 6; stop += 1) {
      await page.keyboard.press("Tab");
      expect(await dialog.evaluate((element) => element.contains(document.activeElement))).toBe(true);
    }
    await dialog.getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }).focus();
    await page.keyboard.press("Space");
    await expect(dialog.getByRole("button", { name: "Concluir" })).toBeEnabled();
  });

  test("keeps a long key name inside a phone's screen", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    const long = anIntegrationKey({
      id: "01960000-0000-7000-8000-0000000000f9",
      name: "Automação da balança rodoviária da unidade de recebimento de grãos de Santa Luzia",
    });
    await storeActiveCompany(page, owner.id);
    await mockApi(
      page,
      keysApi({ "GET /integration-keys": () => ({ status: 200, body: pageOf([long]) }) }),
    );
    await page.goto("/chaves-de-integracao");

    await expect(page.getByText("Automação da balança rodoviária", { exact: false })).toBeVisible();
    await expect(page.getByRole("link", { name: "Nova chave" })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
