import { expect, test } from "@playwright/test";

import { aCompany, aSession, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { tabTo } from "./support/keyboard";
import { mockApi, owner, signedIn, signedOut, storeActiveCompany } from "./support/mock-api";

const created = aCompany({
  id: "new",
  name: "Fazenda Nova",
  kind: "farm",
  membership: { member_id: "m9", role: "restricted", permissions: [], effective_permissions: [] },
});

test.describe("Keyboard only", () => {
  test("signs up, confirms the code, and creates the first company without touching the mouse", async ({
    page,
  }) => {
    let loggedIn = false;
    let companies: ReturnType<typeof aCompany>[] = [];
    const handlers = signedIn({ companies });
    await mockApi(page, {
      ...handlers,
      "GET /me": (request, params) => (loggedIn ? handlers["GET /me"](request, params) : signedOut["GET /me"](request, params)),
      "GET /companies": () => ({ status: 200, body: pageOf(companies) }),
      "GET /company": () => ({ status: 200, body: { data: created } }),
      "POST /users": () => ({ status: 201, body: { data: { ...handlers, id: "u1" } } }),
      "POST /auth/sessions": () => {
        loggedIn = true;
        return { status: 201, body: { data: aSession() } };
      },
      "POST /companies": () => {
        companies = [created];
        return { status: 201, body: { data: created } };
      },
    });

    await page.goto("/cadastro");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Nome completo" })).toBeFocused();
    await page.keyboard.type("Ana Souza");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toBeFocused();
    await page.keyboard.type("52998224725");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("textbox", { name: "Celular" })).toBeFocused();
    await page.keyboard.type("14999991111");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("textbox", { name: "E-mail (opcional)" })).toBeFocused();
    await page.keyboard.type("ana@fazenda.com.br");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("radio", { name: "WhatsApp" })).toBeFocused();
    await page.keyboard.press("ArrowDown", { delay: 60 });
    await expect(page.getByRole("radio", { name: "E-mail" })).toBeChecked();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Criar conta" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/\/confirmar$/);
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();
    await page.keyboard.type("012345");

    await expect(page).toHaveURL(/\/companhias$/);
    await expect(page.getByRole("heading", { name: "Você ainda não tem uma companhia" })).toBeVisible();
    await tabTo(page, page.getByRole("link", { name: "Criar companhia" }));
    await page.keyboard.press("Enter");

    await expect(page).toHaveURL(/\/companhias\/nova$/);
    await expect(page.getByRole("textbox", { name: "Nome da companhia" })).toBeFocused();
    await page.keyboard.type("Fazenda Nova");
    await page.keyboard.press("Tab");
    await page.keyboard.type("52998224725");
    await page.keyboard.press("Tab");
    await expect(page.getByRole("radio", { name: "Fazenda" })).toBeFocused();
    await page.keyboard.press("Space");
    await expect(page.getByRole("radio", { name: "Fazenda" })).toBeChecked();
    await page.keyboard.press("ArrowDown", { delay: 60 });
    await expect(page.getByRole("radio", { name: "Cerealista" })).toBeChecked();
    await page.keyboard.press("ArrowUp", { delay: 60 });
    await expect(page.getByRole("radio", { name: "Fazenda" })).toBeChecked();
    await tabTo(page, page.getByRole("button", { name: "Criar companhia" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Companhia criada.")).toBeVisible();
    await expect(page).toHaveURL(/\/tarefas\/minhas$/);
  });

  test("submits the sign-in form with Enter and shows the field error to a keyboard user", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/entrar");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "E-mail ou celular" })).toBeFocused();

    await page.keyboard.press("Enter");

    await expect(page.getByRole("textbox", { name: "E-mail ou celular" })).toBeFocused();
    await expect(page.getByRole("textbox", { name: "E-mail ou celular" })).toHaveAccessibleDescription(
      "Informe seu e-mail ou celular.",
    );
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("opens and closes the user menu with the keyboard, returning the focus to its button", async ({
    page,
  }) => {
    test.slow();
    await storeActiveCompany(page, owner.id);
    await mockApi(page, signedIn());
    await page.goto("/companhia");
    await waitForHydration(page);
    const trigger = page.locator("header").getByRole("button", { name: "Luan" });

    await tabTo(page, trigger);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Meu perfil" })).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("menu")).toBeHidden();
    await expect(trigger).toBeFocused();

    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Meu perfil" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Minhas sessões" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/perfil\/sessoes$/);
  });

  test("traps the focus in a confirmation, closes it with Esc, and returns the focus to the button that opened it", async ({
    page,
  }) => {
    test.slow();
    await storeActiveCompany(page, owner.id);
    await mockApi(page, signedIn());
    await page.goto("/companhia");
    await waitForHydration(page);
    const opener = page.getByRole("button", { name: "Deixar a companhia" });

    await tabTo(page, opener);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Deixar a companhia Cerealista Boa Safra?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Deixar a companhia" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await expect(page.locator("[data-slot=tooltip-content]")).toHaveCount(0);
    await page.keyboard.press("Escape");

    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test("keeps the focus inside the removal dialog and names why its button is disabled", async ({ page }) => {
    test.slow();
    await storeActiveCompany(page, owner.id);
    await mockApi(page, signedIn());
    await page.goto("/companhia");
    await waitForHydration(page);

    await tabTo(page, page.getByRole("button", { name: "Remover companhia" }));
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Remover a companhia Cerealista Boa Safra?" });
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await expect(dialog).toContainText("O botão é liberado quando o nome estiver igual.");
    await page.keyboard.press("Tab");
    const typed = dialog.getByRole("textbox", { name: "Para confirmar, digite o nome da companhia" });
    await expect(typed).toBeFocused();
    await expect(dialog.getByRole("button", { name: "Remover companhia" })).toBeDisabled();
    await page.keyboard.type("cerealista boa safra");
    await expect(dialog.getByRole("button", { name: "Remover companhia" })).toBeEnabled();
    await expect(page.locator("[data-slot=tooltip-content]")).toHaveCount(0);
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
  });

  test("ends another session from the keyboard and says so", async ({ page }) => {
    test.slow();
    const iphone = aSession({
      id: "s2",
      current: false,
      user_agent:
        "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1",
    });
    let sessions = [aSession(), iphone];
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /auth/sessions": () => ({ status: 200, body: pageOf(sessions) }),
      "DELETE /auth/sessions/*": () => {
        sessions = sessions.filter((session) => session.id !== "s2");
        return { status: 200, body: { data: iphone } };
      },
    });
    await page.goto("/perfil/sessoes");
    await waitForHydration(page);

    const end = page.getByRole("button", { name: "Encerrar a sessão de Safari em iPhone" });
    await tabTo(page, end);
    await page.keyboard.press("Enter");

    await expect(page.getByText("Sessão encerrada.")).toBeVisible();
    await expect(page.getByText("Safari em iPhone")).toHaveCount(0);
    await expect(page.getByText("Você só está conectado neste aparelho.")).toBeVisible();
  });

  test("shows the error of a rejected session end as a toast without losing the list", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /auth/sessions": () => ({
        status: 200,
        body: pageOf([aSession(), aSession({ id: "s2", current: false })]),
      }),
      "DELETE /auth/sessions/*": () => ({
        status: 429,
        body: errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto."),
      }),
    });
    await page.goto("/perfil/sessoes");
    await waitForHydration(page);

    await page.getByRole("button", { name: /^Encerrar a sessão de/ }).click();

    await expect(page.getByText("Muitas tentativas. Aguarde um minuto.")).toBeVisible();
    await expect(page.getByRole("button", { name: /^Encerrar a sessão de/ })).toBeEnabled();
  });

  test("reloads the list when the session had already ended elsewhere", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    let reads = 0;
    await mockApi(page, {
      ...signedIn(),
      "GET /auth/sessions": () => {
        reads += 1;
        return {
          status: 200,
          body: pageOf(reads === 1 ? [aSession(), aSession({ id: "s2", current: false })] : [aSession()]),
        };
      },
      "DELETE /auth/sessions/*": () => ({
        status: 404,
        body: errorBody("not_found", "Registro não encontrado."),
      }),
    });
    await page.goto("/perfil/sessoes");
    await waitForHydration(page);

    await page.getByRole("button", { name: /^Encerrar a sessão de/ }).click();

    await expect(page.getByText("Essa sessão já tinha terminado.")).toBeVisible();
    await expect(page.getByRole("button", { name: /^Encerrar a sessão de/ })).toHaveCount(0);
    await expect(page.getByText("Você só está conectado neste aparelho.")).toBeVisible();
  });
});
