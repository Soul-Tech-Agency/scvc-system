import { expect, test, type Page } from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";
import { codeFor, codesSent, hasNewCode, waitForAuthLimit } from "./support/real-backend";

const LOG = process.env.E2E_BACKEND_LOG;

test.skip(!LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

async function typeCode(page: Page, code: string): Promise<void> {
  await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill(code);
}

test("signs up, confirms, creates a company, renames it, sees the sessions, and signs out", async ({
  page,
}) => {
  test.setTimeout(240_000);
  await waitForAuthLimit();
  const suffix = Date.now().toString(36);
  const email = `e2e-${suffix}@example.com`;
  const mobile = randomMobile();

  await page.goto("/cadastro");
  await page.getByRole("textbox", { name: "Nome completo" }).fill("Pessoa de Teste");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(randomCpf());
  await page.getByRole("textbox", { name: "E-mail" }).fill(email);
  await page.getByRole("textbox", { name: "Celular" }).fill(mobile);
  await page.getByRole("radio", { name: "E-mail" }).check();
  const registered = page.waitForResponse(
    (response) => response.url().endsWith("/users") && response.request().method() === "POST",
  );
  await page.getByRole("button", { name: "Criar conta" }).click();
  const user = (await (await registered).json()) as { data: { id: string } };

  await expect(page).toHaveURL(/\/confirmar$/);
  await expect(page.getByRole("heading", { level: 1, name: "Confirme seu cadastro" })).toBeVisible();
  await expect(page.getByText(`Enviamos um código de 6 dígitos para ${email}.`, { exact: false })).toBeVisible();
  await typeCode(page, await codeFor(user.data.id, "sign_up"));

  await expect(page).toHaveURL(/\/companhias$/, { timeout: 30_000 });
  await expect(page.getByRole("heading", { name: "Você ainda não tem uma companhia" })).toBeVisible();
  await page.getByRole("link", { name: "Criar companhia" }).click();

  await expect(page.getByRole("heading", { level: 1, name: "Criar companhia" })).toBeVisible();
  await page.getByRole("textbox", { name: "Nome da companhia" }).fill("Fazenda E2E");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(randomCpf());
  await page.getByRole("radio", { name: "Fazenda" }).check();
  await page.getByRole("button", { name: "Criar companhia" }).click();
  await expect(page).toHaveURL(/\/$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();

  await page.goto("/companhia");
  await expect(page.getByRole("heading", { level: 1, name: "Dados da companhia" })).toBeVisible();
  await expect(page.getByText("Dono", { exact: true })).toBeVisible();
  const name = page.getByRole("textbox", { name: "Nome da companhia" });
  await expect(name).toHaveValue("Fazenda E2E");
  await name.fill("Fazenda E2E Renomeada");
  await page.getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByText("Alterações salvas.")).toBeVisible();
  await expect(page.locator("header").getByRole("button", { name: /Fazenda E2E Renomeada/ })).toBeVisible();

  await page.goto("/perfil/sessoes");
  await expect(page.getByRole("heading", { level: 1, name: "Minhas sessões" })).toBeVisible();
  await expect(page.getByText("Este dispositivo").first()).toBeVisible();
  await expect(page.getByText("Você só está conectado neste aparelho.")).toBeVisible();

  await page.locator("header").getByRole("button", { name: "Pessoa" }).click();
  await page.getByRole("menuitem", { name: "Sair" }).click();
  await expect(page).toHaveURL(/\/entrar$/);

  const seen = codesSent(user.data.id, "login");
  for (let attempt = 0; ; attempt += 1) {
    await page.goto("/entrar");
    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill(email);
    const asked = page.waitForResponse(
      (response) => response.url().endsWith("/auth/codes") && response.request().method() === "POST",
    );
    await page.getByRole("button", { name: "Receber código" }).click();
    const status = (await asked).status();
    if (status !== 429) {
      expect(status).toBe(202);
      if (await hasNewCode(user.data.id, seen)) break;
    }
    expect(attempt, "the login code was held back on every attempt").toBeLessThan(2);
    await page.waitForTimeout(65_000);
  }
  await expect(page.getByRole("heading", { level: 1, name: "Digite o código" })).toBeVisible();
  const loginCode = await codeFor(user.data.id, "login", seen);
  await typeCode(page, loginCode);
  await expect(page).toHaveURL(/\/$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
  await page.goto("/companhia");
  await expect(page.getByRole("textbox", { name: "Nome da companhia" })).toHaveValue("Fazenda E2E Renomeada");
});
