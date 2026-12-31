import { expect, test, type Page } from "@playwright/test";

import { KEY_CATALOG, SCALE_KEY_SECRET } from "@/features/auth/test/integration-key-factories";
import { aCompany, anIntegrationKey, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { sessionEndsOnUnauthorized } from "./support/session-ends";
import {
  API_URL,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const scale = anIntegrationKey();
const created = { status: 201, body: { data: scale, key: SCALE_KEY_SECRET } };

const lost = () => ({
  status: 401,
  body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
});
const forbidden = () => ({
  status: 403,
  body: errorBody("forbidden", "Você não tem permissão para esta ação."),
});
const serverFailure = () => ({
  status: 500,
  body: errorBody("internal", "Erro interno. Tente novamente."),
});
const notFound = () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") });
const conflict = () => ({
  status: 409,
  body: errorBody("conflict", "O registro foi alterado ao mesmo tempo."),
});

function handlers(extra: Handlers = {}, companies = [owner]): Handlers {
  return {
    ...signedIn({ companies }),
    "GET /permissions": () => ({ status: 200, body: { data: KEY_CATALOG } }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([scale]) }),
    "GET /integration-keys/*": () => ({ status: 200, body: { data: scale } }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}, companies = [owner]) {
  await storeActiveCompany(page, companies[0].id);
  const calls = await mockApi(page, sessionEndsOnUnauthorized(handlers(extra, companies)));
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function fillNewKey(page: Page) {
  await page.getByRole("textbox", { name: "Nome da chave" }).fill("Automação da balança");
  await page.getByRole("checkbox", { name: "Criar Tickets" }).click();
}

async function revokeFirstKey(page: Page) {
  await page.getByRole("button", { name: "Ações de Automação da balança" }).click();
  await page.getByRole("menuitem", { name: "Revogar" }).click();
  const dialog = page.getByRole("alertdialog", { name: "Revogar a chave Automação da balança?" });
  await dialog.getByRole("button", { name: "Revogar" }).click();
  return dialog;
}

test.describe("Chaves de integração and the session", () => {
  test("sends a 401 on the list to /entrar and keeps the path to come back", async ({ page }) => {
    await open(page, "/chaves-de-integracao", { "GET /integration-keys": lost });

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fchaves-de-integracao&motivo=sessao$/);
  });

  test("sends a 401 on a key to /entrar with the address of that key", async ({ page }) => {
    await open(page, `/chaves-de-integracao/${scale.id}`, { "GET /integration-keys/*": lost });

    await expect(page).toHaveURL(
      new RegExp(`/entrar\\?retorno=%2Fchaves-de-integracao%2F${scale.id}&motivo=sessao$`),
    );
  });

  test("sends a 401 on creating a key to /entrar and never shows the key dialog", async ({ page }) => {
    await open(page, "/chaves-de-integracao/nova", { "POST /integration-keys": lost });

    await fillNewKey(page);
    await page.getByRole("button", { name: "Criar chave" }).click();

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fchaves-de-integracao%2Fnova&motivo=sessao$/);
    await expect(page.getByRole("dialog", { name: "Chave criada" })).toHaveCount(0);
  });

  test("sends a 401 on saving a key to /entrar", async ({ page }) => {
    await open(page, `/chaves-de-integracao/${scale.id}`, { "PATCH /integration-keys/*": lost });

    await page.getByRole("checkbox", { name: "Editar Tickets" }).click();
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page).toHaveURL(
      new RegExp(`/entrar\\?retorno=%2Fchaves-de-integracao%2F${scale.id}&motivo=sessao$`),
    );
  });

  test("sends a 401 on revoking a key to /entrar", async ({ page }) => {
    await open(page, "/chaves-de-integracao", { "DELETE /integration-keys/*": lost });

    await revokeFirstKey(page);

    await expect(page).toHaveURL(/\/entrar\?retorno=%2Fchaves-de-integracao&motivo=sessao$/);
  });
});

test.describe("Criar chave when something goes wrong", () => {
  test("keeps what was typed after a server failure, shows the message, and sends again", { tag: "@visual" }, async ({
    page,
  }) => {
    let attempts = 0;
    await open(page, "/chaves-de-integracao/nova", {
      "POST /integration-keys": () => {
        attempts += 1;
        return attempts === 1 ? serverFailure() : created;
      },
    });

    await fillNewKey(page);
    await page.getByRole("button", { name: "Criar chave" }).click();

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome da chave" })).toHaveValue("Automação da balança");
    await expect(page.getByRole("checkbox", { name: "Criar Tickets" })).toBeChecked();
    await expect(page.getByRole("dialog", { name: "Chave criada" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Criar chave" }).click();

    await expect(page.getByRole("dialog", { name: "Chave criada" })).toBeVisible();
    expect(attempts).toBe(2);
  });

  test("keeps what was typed when the connection fails", async ({ page }) => {
    await open(page, "/chaves-de-integracao/nova", { "POST /integration-keys": () => created });
    await page.route(`${API_URL}/integration-keys`, (route) =>
      route.request().method() === "POST" ? route.abort("connectionrefused") : route.fallback(),
    );

    await fillNewKey(page);
    await page.getByRole("button", { name: "Criar chave" }).click();

    await expect(
      page.getByText("Sem conexão com o servidor. Confira a internet e tente de novo."),
    ).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome da chave" })).toHaveValue("Automação da balança");
    await expect(page.getByRole("checkbox", { name: "Criar Tickets" })).toBeChecked();
    await expect(page.getByRole("button", { name: "Criar chave" })).toBeEnabled();
  });

  test("shows a conflict at the top and tries again with the same data", { tag: "@visual" }, async ({ page }) => {
    let attempts = 0;
    await open(page, "/chaves-de-integracao/nova", {
      "POST /integration-keys": () => {
        attempts += 1;
        return attempts === 1 ? conflict() : created;
      },
    });

    await fillNewKey(page);
    await page.getByRole("button", { name: "Criar chave" }).click();

    const alert = page.getByRole("alert").filter({ hasText: "O registro foi alterado ao mesmo tempo." });
    await expect(alert).toBeVisible();
    await expect(alert).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await alert.getByRole("button", { name: "Tentar de novo" }).click();

    await expect(page.getByRole("dialog", { name: "Chave criada" })).toBeVisible();
    expect(attempts).toBe(2);
  });

  test("unticks the permissions the member no longer holds after a 403 and sends the rest", { tag: "@visual" }, async ({
    page,
  }) => {
    let held = ["integration_key:read", "integration_key:create", "ticket:read", "ticket:create", "manual_ticket:manage"];
    const member = () =>
      aCompany({
        id: "c8",
        name: "Cerealista Automação",
        membership: { member_id: "m8", role: "restricted", permissions: held, effective_permissions: held },
      });
    const sent: unknown[] = [];
    await open(
      page,
      "/chaves-de-integracao/nova",
      {
        "GET /companies": () => ({ status: 200, body: pageOf([member()]) }),
        "GET /company": () => ({ status: 200, body: { data: member() } }),
        "POST /integration-keys": (request) => {
          sent.push(request.postDataJSON());
          if (sent.length > 1) return created;
          held = ["integration_key:read", "integration_key:create", "ticket:read"];
          return forbidden();
        },
      },
      [member()],
    );

    await page.getByRole("textbox", { name: "Nome da chave" }).fill("Automação da balança");
    await page.getByRole("checkbox", { name: "Ver Tickets" }).click();
    await page.getByRole("checkbox", { name: "Criar Tickets" }).click();
    await page.getByRole("button", { name: "Criar chave" }).click();

    const alert = page.getByRole("alert").filter({ hasText: "Você não tem permissão para esta ação." });
    await expect(alert).toBeVisible();
    await expect(
      alert.getByText("Algumas permissões foram desmarcadas porque você não as tem mais."),
    ).toBeVisible();
    await expect(page.getByRole("checkbox", { name: "Criar Tickets" })).not.toBeChecked();
    await expect(page.getByRole("checkbox", { name: "Criar Tickets" })).toBeDisabled();
    await expect(page.getByRole("checkbox", { name: "Ver Tickets" })).toBeChecked();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Criar chave" }).click();

    await expect(page.getByRole("dialog", { name: "Chave criada" })).toBeVisible();
    expect(sent).toEqual([
      { name: "Automação da balança", permissions: ["ticket:read", "ticket:create"] },
      { name: "Automação da balança", permissions: ["ticket:read"] },
    ]);
  });

  test("shows a 422 about the permissions under the matrix", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/chaves-de-integracao/nova", {
      "POST /integration-keys": () => ({
        status: 422,
        body: errorBody("invalid", "Marque pelo menos uma permissão válida.", "permissions"),
      }),
    });

    await fillNewKey(page);
    await page.getByRole("button", { name: "Criar chave" }).click();

    await expect(page.getByText("Marque pelo menos uma permissão válida.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows the copy failure in the dialog when the browser blocks the clipboard", { tag: "@visual" }, async ({ page }) => {
    await page.addInitScript(() => {
      const blocked = () => Promise.reject(new DOMException("blocked", "NotAllowedError"));
      if (navigator.clipboard) {
        Object.defineProperty(navigator.clipboard, "writeText", { value: blocked, configurable: true });
      }
    });
    await open(page, "/chaves-de-integracao/nova", { "POST /integration-keys": () => created });

    await fillNewKey(page);
    await page.getByRole("button", { name: "Criar chave" }).click();
    const dialog = page.getByRole("dialog", { name: "Chave criada" });
    await dialog.getByRole("button", { name: "Copiar chave" }).click();

    await expect(dialog.getByText("Não foi possível copiar. Selecione a chave e copie.")).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Copiar chave" })).toBeVisible();
    await expect(dialog.getByRole("textbox", { name: "Chave de integração" })).toHaveValue(SCALE_KEY_SECRET);
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" }).click();
    await dialog.getByRole("button", { name: "Concluir" }).click();
    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
  });
});

test.describe("Editar chave when something goes wrong", () => {
  test("shows a key revoked before saving at the top, with the way back to the list", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/chaves-de-integracao/${scale.id}`, { "PATCH /integration-keys/*": notFound });

    await page.getByRole("checkbox", { name: "Editar Tickets" }).click();
    await page.getByRole("button", { name: "Salvar" }).click();

    const alert = page.getByRole("alert").filter({ hasText: "Registro não encontrado." });
    await expect(alert).toBeVisible();
    await expect(alert).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await alert.getByRole("link", { name: "Voltar para chaves" }).click();

    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
  });

  test("shows a conflict at the top, with Atualizar, which loads the key again", async ({ page }) => {
    await open(page, `/chaves-de-integracao/${scale.id}`, { "PATCH /integration-keys/*": conflict });

    await page.getByRole("textbox", { name: "Nome da chave" }).fill("Outro nome");
    await page.getByRole("button", { name: "Salvar" }).click();

    const alert = page.getByRole("alert").filter({ hasText: "O registro foi alterado ao mesmo tempo." });
    await expect(alert).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome da chave" })).toHaveValue("Outro nome");
    await alert.getByRole("button", { name: "Atualizar" }).click();

    await expect(page.getByRole("textbox", { name: "Nome da chave" })).toHaveValue(scale.name);
    await expect(alert).toHaveCount(0);
  });

  test("keeps the edits after a server failure", async ({ page }) => {
    await open(page, `/chaves-de-integracao/${scale.id}`, { "PATCH /integration-keys/*": serverFailure });

    await page.getByRole("textbox", { name: "Nome da chave" }).fill("Outro nome");
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible();
    await expect(page.getByRole("textbox", { name: "Nome da chave" })).toHaveValue("Outro nome");
    await expect(page.getByRole("button", { name: "Salvar" })).toBeEnabled();
    await expect(page).toHaveURL(new RegExp(`/chaves-de-integracao/${scale.id}$`));
  });

  test("shows the API's message and keeps the dialog open when the revoke is refused", async ({ page }) => {
    await open(page, `/chaves-de-integracao/${scale.id}`, { "DELETE /integration-keys/*": forbidden });

    await page.getByRole("button", { name: "Revogar chave" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Revogar a chave Automação da balança?" });
    await dialog.getByRole("button", { name: "Revogar" }).click();

    await expect(page.getByText("Você não tem permissão para esta ação.")).toBeVisible();
    await expect(dialog).toBeVisible();
    await expect(page).toHaveURL(new RegExp(`/chaves-de-integracao/${scale.id}$`));
  });
});

test.describe("Revogar chave from the list when something goes wrong", () => {
  test("says the key had already been revoked and reads the list again on a 404", async ({ page }) => {
    let gone = false;
    await open(page, "/chaves-de-integracao", {
      "GET /integration-keys": () => ({ status: 200, body: pageOf(gone ? [] : [scale]) }),
      "DELETE /integration-keys/*": () => {
        gone = true;
        return notFound();
      },
    });

    const dialog = await revokeFirstKey(page);

    await expect(page.getByText("Essa chave já tinha sido revogada.")).toBeVisible();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("link", { name: "Automação da balança" })).toHaveCount(0);
    await expect(page.getByText("Nenhuma chave de integração")).toBeVisible();
  });

  test("keeps the dialog open with the API's message on a conflict and reads the list again", async ({
    page,
  }) => {
    let reads = 0;
    await open(page, "/chaves-de-integracao", {
      "GET /integration-keys": () => {
        reads += 1;
        return { status: 200, body: pageOf([scale]) };
      },
      "DELETE /integration-keys/*": conflict,
    });

    const dialog = await revokeFirstKey(page);

    await expect(page.getByText("O registro foi alterado ao mesmo tempo.")).toBeVisible();
    await expect(dialog).toBeVisible();
    await expect.poll(() => reads).toBeGreaterThanOrEqual(2);
  });

  test("keeps the dialog open with the API's message when the revoke is refused", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/chaves-de-integracao", { "DELETE /integration-keys/*": forbidden });

    const dialog = await revokeFirstKey(page);

    await expect(page.getByText("Você não tem permissão para esta ação.")).toBeVisible();
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });
});
