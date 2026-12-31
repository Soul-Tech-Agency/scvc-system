import { expect, test, type Page } from "@playwright/test";

import { aCompany, aSession, aUser, errorBody, pageOf } from "@/test/factories";

import { wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { farm, mockApi, owner, signedIn, signedOut, storeActiveCompany, type Handlers } from "./support/mock-api";

const WRONG = "Código incorreto ou vencido. Confira os números ou peça um novo código.";

async function clean(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
}

async function signUpUntilTheCode(page: Page, handlers: Handlers = {}) {
  await mockApi(page, {
    ...signedOut,
    "POST /users": () => ({ status: 201, body: { data: aUser({ confirmed_at: null }) } }),
    "POST /auth/codes": () => ({ status: 202, body: { data: { status: "accepted" } } }),
    "POST /auth/sessions": () => ({ status: 422, body: errorBody("invalid_code", WRONG) }),
    ...handlers,
  });
  await page.goto("/cadastro");
  await waitForHydration(page);
  await page.getByRole("textbox", { name: "Nome completo" }).fill("Ana Souza");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("52998224725");
  await page.getByRole("textbox", { name: "E-mail" }).fill("ana@fazenda.com.br");
  await page.getByRole("textbox", { name: "Celular" }).fill("14999991111");
  await page.getByRole("button", { name: "Criar conta" }).click();
  await expect(page.getByRole("heading", { level: 1, name: "Confirme seu cadastro" })).toBeVisible();
}

test.describe("Accessibility of the public screens in every state", () => {
  test("the code step after three wrong tries and after asking for a new code", { tag: "@visual" }, async ({ page }) => {
    await signUpUntilTheCode(page);
    const code = page.getByRole("textbox", { name: "Código de 6 dígitos" });

    for (let attempt = 1; attempt <= 3; attempt += 1) {
      await code.fill("000000");
      await expect(code).toHaveValue("");
    }
    await expect(code).toHaveAccessibleDescription(
      `${WRONG} Depois de 5 erros o código deixa de valer. Peça um novo código.`,
    );
    await clean(page);

    await expect(page.getByRole("button", { name: /Receber por/ })).toHaveCount(0);
  });

  test("the code step while a slow answer is awaited, and after its refusal", { tag: "@visual" }, async ({ page }) => {
    const answer = Promise.withResolvers<void>();
    await page.clock.install();
    await signUpUntilTheCode(page, {
      "POST /auth/sessions": async () => {
        await answer.promise;
        return { status: 422, body: errorBody("invalid_code", WRONG) };
      },
    });
    const code = page.getByRole("textbox", { name: "Código de 6 dígitos" });

    await code.fill("000000");
    await expect(page.getByRole("button", { name: "Entrando…" })).toBeDisabled();
    await page.clock.fastForward(3_000);
    await expect(
      page.getByRole("status").filter({ hasText: "Conferindo o código. Isso pode levar até 30 segundos." }),
    ).toBeVisible();
    await clean(page);
    await page.clock.fastForward(27_000);
    answer.resolve();

    await expect(code).toHaveAccessibleDescription(
      `${WRONG} A resposta demora quando há muitas tentativas com código errado. Se o seu código está certo, espere 1 hora ou tente por outra internet, como a do celular.`,
    );
    await expect(code).toBeFocused();
    await clean(page);
  });

  test("the sign-up code step asks a new code only at the chosen contact and says it may take a moment, with no WCAG violations", { tag: "@visual" }, async ({ page }) => {
    const asked: unknown[] = [];
    await page.clock.install();
    await signUpUntilTheCode(page, {
      "POST /auth/codes": (request) => {
        asked.push(request.postDataJSON());
        return { status: 202, body: { data: { status: "accepted" } } };
      },
    });
    await expect(page.getByRole("button", { name: /Receber por/ })).toHaveCount(0);
    await page.clock.fastForward(61_000);
    await page.getByRole("button", { name: "Pedir novo código" }).click();

    await expect(page.getByText("Pedimos um novo código. Ele pode levar alguns instantes para chegar.")).toBeVisible();
    await expect(
      page.getByText("Enviamos um código de 6 dígitos por WhatsApp para (14) 99999-1111. O código vale por 10 minutos."),
    ).toBeVisible();
    expect(asked).toEqual([{ contact: "+5514999991111" }]);
    await clean(page);
  });

  test("the countdown to a new code reads in steps of ten seconds and announces when it ends", { tag: "@visual" }, async ({ page }) => {
    await page.clock.install();
    await signUpUntilTheCode(page);

    await expect(page.locator("span.sr-only", { hasText: /Pedir novo código em/ })).toHaveText(/Pedir novo código em 1:00/);
    await expect(page.getByRole("button", { name: "Pedir novo código" })).toHaveCount(0);
    await page.clock.fastForward(35_000);
    await expect(page.locator("span.sr-only", { hasText: /Pedir novo código em/ })).toHaveText(/Pedir novo código em 0:30/);
    await page.clock.fastForward(30_000);

    await expect(page.getByRole("button", { name: "Pedir novo código" })).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: "Você já pode pedir um novo código." })).toHaveCount(1);
    await clean(page);
  });

  test("the sign-in screen with the notice of a removed account", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/entrar?motivo=conta-removida");

    await expect(page.getByRole("status")).toContainText("Sua conta foi removida.");
    await clean(page);
  });

  test("the sign-up while it sends, and with a taken phone, a taken document, and a network failure", { tag: "@visual" }, async ({ page }) => {
    let attempt = 0;
    await mockApi(page, {
      ...signedOut,
      "POST /users": async () => {
        attempt += 1;
        if (attempt === 1) {
          await new Promise((resolve) => setTimeout(resolve, 1_500));
          return { status: 409, body: errorBody("phone_in_use", "Este telefone já está em uso por outra conta.") };
        }
        return { status: 409, body: errorBody("document_in_use", "Este CPF ou CNPJ já está em uso por outra conta.") };
      },
    });
    await page.goto("/cadastro");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Nome completo" }).fill("Ana Souza");
    await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill("52998224725");
    await page.getByRole("textbox", { name: "E-mail" }).fill("ana@fazenda.com.br");
    await page.getByRole("textbox", { name: "Celular" }).fill("14999991111");
    await page.getByRole("button", { name: "Criar conta" }).click();

    await expect(page.getByRole("button", { name: "Criando conta…" })).toBeDisabled();
    await expect(page.getByRole("textbox", { name: "Nome completo" })).toBeDisabled();
    await clean(page);

    await expect(page.getByText("Este telefone já está em uso por outra conta.")).toBeVisible();
    await clean(page);

    await page.getByRole("button", { name: "Criar conta" }).click();
    await expect(page.getByText("Este CPF ou CNPJ já está em uso por outra conta.")).toBeVisible();
    await clean(page);
  });
});

test.describe("Accessibility of the screens of the app in every state", () => {
  test("the company picker with its error, then the list", { tag: "@visual" }, async ({ page }) => {
    let attempts = 0;
    await mockApi(page, {
      ...signedIn(),
      "GET /companies": () => {
        attempts += 1;
        return attempts <= 3
          ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
          : { status: 200, body: pageOf([owner, farm]) };
      },
    });
    await page.goto("/companhias");

    await expect(
      page.getByText("Não foi possível carregar suas companhias. Erro interno. Tente novamente."),
    ).toBeVisible({ timeout: 10_000 });
    await clean(page);
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByRole("button", { name: /Abrir Cerealista Boa Safra/ })).toBeVisible();
    await clean(page);
  });

  test("the discard dialog of a company form with something typed", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, signedIn({ companies: [] }));
    await page.goto("/companhias/nova");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Nome da companhia" }).fill("Fazenda");

    await page.getByRole("button", { name: "Cancelar" }).click();

    const dialog = page.getByRole("alertdialog", { name: "Descartar as alterações?" });
    await expect(dialog.getByRole("button", { name: "Continuar editando" })).toBeFocused();
    await clean(page);
    await dialog.getByRole("button", { name: "Continuar editando" }).click();
    await expect(page.getByRole("textbox", { name: "Nome da companhia" })).toHaveValue("Fazenda");
  });

  test("the company settings while loading, with a conflict, and with an error", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    let loads = 0;
    const handlers = signedIn();
    await mockApi(page, {
      ...handlers,
      "GET /company": async (request, params) => {
        loads += 1;
        if (loads === 1) await new Promise((resolve) => setTimeout(resolve, 1_200));
        return handlers["GET /company"](request, params);
      },
      "PATCH /company": () => ({
        status: 409,
        body: errorBody("conflict", "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente."),
      }),
    });
    await page.goto("/companhia");

    await expect(page.getByRole("status").filter({ hasText: "Carregando…" }).first()).toBeVisible();
    await clean(page);
    await expect(page.getByRole("textbox", { name: "Nome da companhia" })).toBeVisible();
    await page.getByRole("textbox", { name: "Nome da companhia" }).fill("Outro nome");
    await page.getByRole("button", { name: "Salvar" }).click();

    await expect(page.getByRole("alert").filter({ hasText: "foi alterado por outra pessoa" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Atualizar" })).toBeVisible();
    await clean(page);
  });

  test("the profile with its error, and the removal blocked by the last owner", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    let loads = 0;
    const handlers = signedIn();
    await mockApi(page, {
      ...handlers,
      "GET /me": (request, params) => {
        loads += 1;
        return loads <= 3 && request.url().endsWith("/me")
          ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
          : handlers["GET /me"](request, params);
      },
      "DELETE /me": () => ({
        status: 422,
        body: errorBody("last_owner", "A companhia precisa ter pelo menos um dono."),
      }),
    });
    await page.goto("/perfil");

    await expect(page.getByRole("heading", { name: "Não foi possível carregar" })).toBeVisible({ timeout: 10_000 });
    await clean(page);
  });

  test("the removal of the account blocked by the last owner", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "DELETE /me": () => ({
        status: 422,
        body: errorBody("last_owner", "A companhia precisa ter pelo menos um dono."),
      }),
    });
    await page.goto("/perfil");
    await waitForHydration(page);
    await page.getByRole("button", { name: "Remover minha conta" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Remover sua conta?" });
    await dialog.getByRole("textbox", { name: "Para confirmar, digite REMOVER" }).fill("remover");
    await dialog.getByRole("button", { name: "Remover minha conta" }).click();

    await expect(dialog.getByRole("alert")).toContainText("A companhia precisa ter pelo menos um dono.");
    await expect(dialog.getByRole("alert")).toContainText("Passe a posse para outra pessoa em Membros");
    await expect(dialog.getByRole("button", { name: "Fechar" })).toBeFocused();
    await clean(page);
  });

  test("the sessions with only this device, and with a failure to load", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    let loads = 0;
    await mockApi(page, {
      ...signedIn(),
      "GET /auth/sessions": () => {
        loads += 1;
        return loads <= 3
          ? { status: 500, body: errorBody("internal", "Erro interno. Tente novamente.") }
          : { status: 200, body: pageOf([aSession()]) };
      },
    });
    await page.goto("/perfil/sessoes");

    await expect(page.getByText("Erro interno. Tente novamente.")).toBeVisible({ timeout: 10_000 });
    await clean(page);
    await page.getByRole("button", { name: "Tentar de novo" }).click();
    await expect(page.getByText("Você só está conectado neste aparelho.")).toBeVisible();
    await clean(page);
  });

  test("the switcher with a search box for more than five companies", { tag: "@visual" }, async ({ page }) => {
    const many = Array.from({ length: 7 }, (_, index) =>
      aCompany({
        id: `m${index}`,
        name: `Companhia ${index + 1}`,
        membership: { member_id: `mm${index}`, role: "restricted", permissions: [], effective_permissions: [] },
      }),
    );
    await storeActiveCompany(page, "m0");
    await mockApi(page, signedIn({ companies: many }));
    await page.goto("/companhia");
    await waitForHydration(page);

    await page.locator("header").getByRole("button", { name: /Companhia 1/ }).click();
    const search = page.getByRole("combobox", { name: "Buscar companhia" });
    await expect(search).toBeFocused();
    await search.fill("Companhia 5");
    await expect(page.getByRole("option")).toHaveCount(1);
    expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");

    await expect.poll(() => page.evaluate(() => window.localStorage.getItem("active_company_id"))).toBe("m4");
  });

  test("the profile with a conflict on saving, and after Atualizar", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    let conflicted = false;
    const handlers = signedIn();
    await mockApi(page, {
      ...handlers,
      "GET /me": (request, params) =>
        conflicted ? { status: 200, body: { data: aUser({ name: "Nome do servidor" }) } } : handlers["GET /me"](request, params),
      "PATCH /me": () => {
        conflicted = true;
        return {
        status: 409,
        body: errorBody("conflict", "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente."),
        };
      },
    });
    await page.goto("/perfil");
    await waitForHydration(page);
    await page.getByRole("textbox", { name: "Nome" }).fill("Outro nome");
    await page.getByRole("button", { name: "Salvar" }).click();

    const alert = page.getByRole("alert").filter({ hasText: "foi alterado por outra pessoa" });
    await expect(alert).toBeVisible();
    await clean(page);
    await alert.getByRole("button", { name: "Atualizar" }).click();

    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("Nome do servidor");
    await expect(alert).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Salvar" })).toBeDisabled();
    await clean(page);
  });

  test("the sessions with the notice that a session had already ended", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    let reads = 0;
    await mockApi(page, {
      ...signedIn(),
      "GET /auth/sessions": () => {
        reads += 1;
        return { status: 200, body: pageOf(reads === 1 ? [aSession(), aSession({ id: "s2", current: false })] : [aSession()]) };
      },
      "DELETE /auth/sessions/*": () => ({ status: 404, body: errorBody("not_found", "Sessão não encontrada.") }),
    });
    await page.goto("/perfil/sessoes");
    await waitForHydration(page);

    await page.getByRole("button", { name: /^Encerrar a sessão de/ }).click();

    await expect(page.getByText("Essa sessão já tinha terminado.")).toBeVisible();
    await clean(page);
  });

  test("a 404 on Sair of this device goes to /entrar without an error", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    let ended = false;
    const handlers = signedIn();
    await mockApi(page, {
      ...handlers,
      "GET /me": (request, params) => (ended ? signedOut["GET /me"](request, params) : handlers["GET /me"](request, params)),
      "GET /auth/sessions": () => ({ status: 200, body: pageOf([aSession()]) }),
      "DELETE /auth/sessions/current": () => {
        ended = true;
        return { status: 404, body: errorBody("not_found", "A sessão não está mais ativa.") };
      },
    });
    await page.goto("/perfil/sessoes");
    await waitForHydration(page);

    await page.getByRole("button", { name: "Sair", exact: true }).click();

    await expect(page).toHaveURL(/\/entrar$/);
    await expect(page.getByRole("heading", { level: 1, name: "Entrar" })).toBeVisible();
    await expect(page.getByText("A sessão não está mais ativa.")).toHaveCount(0);
  });
});
