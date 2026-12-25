import { expect, test, type Page } from "@playwright/test";

import { aUser, errorBody } from "@/test/factories";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { tabTo } from "./support/keyboard";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const OLD_EMAIL = "lauro@fazenda.com.br";
const OLD_PHONE = "+5514999991111";

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

function accountApi(overrides: Handlers = {}) {
  const state = { email: OLD_EMAIL, phone: OLD_PHONE };
  const handlers: Handlers = {
    ...signedIn(),
    "GET /me": () => ({ status: 200, body: { data: aUser({ email: state.email, phone: state.phone }) } }),
    "POST /me/contact-changes": (request) => {
      const body = request.postDataJSON() as { email?: string; phone?: string };
      return {
        status: 202,
        body: {
          data: {
            id: "cc1",
            channel: body.email ? "email" : "whatsapp",
            destination: body.email ?? body.phone,
            created_at: "2026-10-15T10:00:00Z",
          },
        },
      };
    },
    "POST /auth/contact-changes": (request) => {
      const body = request.postDataJSON() as { email?: string; phone?: string };
      if (body.email) state.email = body.email;
      if (body.phone) state.phone = body.phone;
      return {
        status: 200,
        body: { data: { channel: body.email ? "email" : "whatsapp", destination: body.email ?? body.phone } },
      };
    },
    ...overrides,
  };
  return { handlers, state };
}

async function openEmailDialog(page: Page) {
  await page.goto("/perfil");
  await waitForHydration(page);
  await page.getByRole("button", { name: "Alterar e-mail" }).click();
  return page.getByRole("dialog", { name: "Alterar e-mail" });
}

test.describe("Alterar e-mail ou celular: errors", () => {
  test("announces an e-mail in use under the field and keeps the focus there", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers } = accountApi({
      "POST /me/contact-changes": () => ({
        status: 422,
        body: errorBody("contact_in_use", "Este e-mail ou telefone já está em uso por outra conta."),
      }),
    });
    await mockApi(page, handlers);
    const dialog = await openEmailDialog(page);
    const field = dialog.getByRole("textbox", { name: "Novo e-mail" });

    await field.fill("ana@fazenda.com.br");
    await dialog.getByRole("button", { name: "Receber código" }).click();

    await expect(field).toHaveAccessibleDescription("Este e-mail ou telefone já está em uso por outra conta.");
    await expect(field).toBeFocused();
    await expect(dialog).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("refuses the current e-mail before asking the API", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers } = accountApi();
    const calls = await mockApi(page, handlers);
    const dialog = await openEmailDialog(page);
    const field = dialog.getByRole("textbox", { name: "Novo e-mail" });

    await field.fill(OLD_EMAIL.toUpperCase());
    await dialog.getByRole("button", { name: "Receber código" }).click();

    await expect(field).toHaveAccessibleDescription("Este já é o seu contato atual.");
    await expect(field).toBeFocused();
    expect(calls).not.toContain("POST /me/contact-changes");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("shows too many requests in an alert inside the dialog", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers } = accountApi({
      "POST /me/contact-changes": () => ({
        status: 429,
        body: errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto."),
      }),
    });
    await mockApi(page, handlers);
    const dialog = await openEmailDialog(page);

    await dialog.getByRole("textbox", { name: "Novo e-mail" }).fill("nova@fazenda.com.br");
    await dialog.getByRole("button", { name: "Receber código" }).click();

    await expect(dialog.getByRole("alert")).toContainText("Muitas tentativas. Aguarde um minuto.");
    await expect(dialog.getByRole("textbox", { name: "Novo e-mail" })).toHaveValue("nova@fazenda.com.br");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("clears a wrong code, announces it, and keeps the dialog open", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers } = accountApi({
      "POST /auth/contact-changes": () => ({
        status: 422,
        body: errorBody(
          "invalid_code",
          "Código incorreto ou vencido. Confira os números ou peça um novo código.",
        ),
      }),
    });
    await mockApi(page, handlers);
    const first = await openEmailDialog(page);
    await first.getByRole("textbox", { name: "Novo e-mail" }).fill("nova@fazenda.com.br");
    await first.getByRole("button", { name: "Receber código" }).click();
    const second = page.getByRole("dialog", { name: "Confirme o novo e-mail" });
    const code = second.getByRole("textbox", { name: "Código de 6 dígitos" });
    await expect(code).toBeFocused();

    await page.keyboard.type("111111");

    await expect(
      second.getByText("Código incorreto ou vencido. Confira os números ou peça um novo código."),
    ).toBeVisible();
    await expect(code).toBeFocused();
    await expect(code).toHaveValue("");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("fits the dialog in the phone's screen with the actions in sight", async ({ page }) => {
    test.skip(!isPhone(page), "phone only");
    await storeActiveCompany(page, owner.id);
    const { handlers } = accountApi();
    await mockApi(page, handlers);
    const dialog = await openEmailDialog(page);

    await expect(dialog.getByRole("button", { name: "Receber código" })).toBeInViewport();
    await expect(dialog.getByRole("button", { name: "Já tenho um código" })).toBeInViewport();
    const sizes = await Promise.all(
      [
        dialog.getByRole("textbox", { name: "Novo e-mail" }),
        dialog.getByRole("button", { name: "Receber código" }),
        dialog.getByRole("button", { name: "Cancelar" }),
        dialog.getByRole("button", { name: "Já tenho um código" }),
        page.getByRole("button", { name: "Alterar celular", includeHidden: true }),
      ].map((target) => target.boundingBox()),
    );
    for (const box of sizes) expect(box?.height ?? 0).toBeGreaterThanOrEqual(43.5);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Alterar e-mail ou celular: flows", () => {
  test("confirms a code the person already has, typing the contact again", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers, state } = accountApi();
    const calls = await mockApi(page, handlers);
    const first = await openEmailDialog(page);

    await first.getByRole("button", { name: "Já tenho um código" }).click();
    const dialog = page.getByRole("dialog", { name: "Confirme o novo e-mail" });
    await expect(dialog.getByRole("textbox", { name: "Novo e-mail" })).toHaveAccessibleDescription(
      "Digite o mesmo e-mail para o qual pedimos o código.",
    );
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("textbox", { name: "Novo e-mail" }).fill("nova@fazenda.com.br");
    await dialog.getByRole("textbox", { name: "Código de 6 dígitos" }).focus();
    await page.keyboard.type("654321");

    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByText("E-mail alterado.")).toBeVisible();
    await expect(page.getByText("nova@fazenda.com.br").first()).toBeVisible();
    expect(state.email).toBe("nova@fazenda.com.br");
    expect(calls).not.toContain("POST /me/contact-changes");
  });

  test("changes the celular with the keyboard only and returns the focus to its button", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers } = accountApi();
    await mockApi(page, handlers);
    await page.goto("/perfil");
    await waitForHydration(page);
    const change = page.getByRole("button", { name: "Alterar celular" });

    await page.getByRole("textbox", { name: "Nome" }).focus();
    await tabTo(page, change, 6);
    await page.keyboard.press("Enter");
    const first = page.getByRole("dialog", { name: "Alterar celular" });
    await expect(first.getByRole("textbox", { name: "Novo celular" })).toBeFocused();
    await page.keyboard.type("14977776666");
    await expect(first.getByRole("textbox", { name: "Novo celular" })).toHaveValue("(14) 97777-6666");
    await page.keyboard.press("Enter");

    const second = page.getByRole("dialog", { name: "Confirme o novo celular" });
    await expect(second.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();
    await page.keyboard.type("012345");

    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(change).toBeFocused();
    await expect(page.getByText("Celular alterado.")).toBeVisible();
    await expect(page.getByText("(14) 97777-6666").first()).toBeVisible();
  });

  test("goes back to correct the e-mail and says the earlier code stops working", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers } = accountApi();
    const calls = await mockApi(page, handlers);
    const first = await openEmailDialog(page);
    await first.getByRole("textbox", { name: "Novo e-mail" }).fill("errada@fazenda.com.br");
    await first.getByRole("button", { name: "Receber código" }).click();
    const second = page.getByRole("dialog", { name: "Confirme o novo e-mail" });

    await second.getByRole("button", { name: "Corrigir o e-mail" }).click();

    const dialog = page.getByRole("dialog", { name: "Alterar e-mail" });
    await expect(dialog.getByRole("textbox", { name: "Novo e-mail" })).toHaveValue("errada@fazenda.com.br");
    await expect(dialog.getByRole("textbox", { name: "Novo e-mail" })).toBeFocused();
    await expect(dialog.getByText("O código enviado antes deixa de valer.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(calls.filter((call) => call === "POST /me/contact-changes")).toHaveLength(1);
  });

  test("shows a focus indicator on every stop of the first step", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers } = accountApi();
    await mockApi(page, handlers);
    const dialog = await openEmailDialog(page);
    await expect(dialog.getByRole("textbox", { name: "Novo e-mail" })).toBeFocused();

    expect(await focusIndicatorProblems(page, 5)).toEqual([]);
    await expect(dialog).toBeVisible();
  });

  test("keeps the focus inside the dialog while tabbing and closes with Esc", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    const { handlers } = accountApi();
    await mockApi(page, handlers);
    const dialog = await openEmailDialog(page);
    const opener = page.getByRole("button", { name: "Alterar e-mail" });

    for (let stop = 0; stop < 8; stop += 1) {
      await page.keyboard.press("Tab");
      const inside = await page.evaluate(() => document.activeElement?.closest("[role='dialog']") !== null);
      expect(inside).toBe(true);
    }
    await page.keyboard.press("Escape");

    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test("warns that the e-mail did not change and then applies it on Atualizar", { tag: "@visual" }, async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== "desktop", "waits for the whole polling time once");
    test.setTimeout(90_000);
    await storeActiveCompany(page, owner.id);
    const { handlers, state } = accountApi({
      "POST /auth/contact-changes": () => ({
        status: 200,
        body: { data: { channel: "email", destination: "nova@fazenda.com.br" } },
      }),
    });
    await mockApi(page, handlers);
    const first = await openEmailDialog(page);
    await first.getByRole("textbox", { name: "Novo e-mail" }).fill("nova@fazenda.com.br");
    await first.getByRole("button", { name: "Receber código" }).click();
    await page.getByRole("dialog", { name: "Confirme o novo e-mail" }).getByRole("textbox", {
      name: "Código de 6 dígitos",
    }).focus();
    await page.keyboard.type("012345");

    await expect(page.getByText("Código confirmado. Estamos atualizando seu e-mail.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Alterar e-mail" })).toHaveAttribute("aria-disabled", "true");
    const warning = page.getByRole("status").filter({ hasText: "Seu e-mail ainda não mudou" });
    await expect(warning).toBeVisible({ timeout: 30_000 });
    await expect(warning).toContainText(`o e-mail continua ${OLD_EMAIL}.`);
    await expect(page.getByRole("button", { name: "Alterar e-mail" }).first()).not.toHaveAttribute(
      "aria-disabled",
      "true",
    );
    expect(await wcagViolations(page)).toEqual([]);

    state.email = "nova@fazenda.com.br";
    await warning.getByRole("button", { name: "Atualizar" }).click();

    await expect(page.getByText("E-mail alterado.")).toBeVisible();
    await expect(warning).toHaveCount(0);
    await expect(page.getByText("nova@fazenda.com.br").first()).toBeVisible();
  });
});
