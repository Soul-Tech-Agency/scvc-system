import { readFileSync } from "node:fs";

import { expect, test, type Page } from "@playwright/test";

import { randomCpf, randomMobile } from "./support/documents";

const LOG = process.env.E2E_BACKEND_LOG;
const ANSI = new RegExp(`${String.fromCharCode(27)}\\[[0-9;]*m`, "g");

test.skip(!LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

async function codeFor(userId: string, purpose: "sign_up" | "login"): Promise<string> {
  const pattern = new RegExp(`user_id=${userId} purpose=${purpose} code="(\\d{6})"`, "g");
  let code: string | null = null;
  await expect
    .poll(
      () => {
        const text = readFileSync(LOG ?? "", "utf8").replace(ANSI, "");
        const matches = [...text.matchAll(pattern)];
        code = matches.at(-1)?.[1] ?? null;
        return code;
      },
      { timeout: 10_000 },
    )
    .not.toBeNull();
  return code ?? "";
}

async function typeCode(page: Page, code: string): Promise<void> {
  await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill(code);
}

test("signs up, confirms, creates a company, renames it, sees the sessions, and signs out", async ({
  page,
}) => {
  test.setTimeout(240_000);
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

  await expect(page).toHaveURL(/\/companhias$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { name: "Você ainda não tem uma companhia" })).toBeVisible();
  await page.getByRole("link", { name: "Criar companhia" }).click();

  await expect(page.getByRole("heading", { level: 1, name: "Criar companhia" })).toBeVisible();
  await page.getByRole("textbox", { name: "Nome da companhia" }).fill("Fazenda E2E");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(randomCpf());
  await page.getByRole("radio", { name: "Fazenda" }).check();
  await page.getByRole("button", { name: "Criar companhia" }).click();
  await expect(page).toHaveURL(/\/$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();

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

  let loginCode = "";
  await expect(async () => {
    await page.goto("/entrar");
    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill(email);
    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Digite o código" })).toBeVisible();
    loginCode = await codeFor(user.data.id, "login");
  }).toPass({ timeout: 150_000, intervals: [0, 65_000] });
  await typeCode(page, loginCode);
  await expect(page).toHaveURL(/\/$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { level: 1, name: "Resumo" })).toBeVisible();
  await page.goto("/companhia");
  await expect(page.getByRole("textbox", { name: "Nome da companhia" })).toHaveValue("Fazenda E2E Renomeada");
});
