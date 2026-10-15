import { expect, test, type Page } from "@playwright/test";

import { randomAlphanumericCnpj, randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, codeFor, codesSent, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const IPHONE =
  "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1";

const activeCompanyId = (page: Page) =>
  page.evaluate(() => window.localStorage.getItem("active_company_id"));

function brasilia(iso: string): string {
  const parts = new Intl.DateTimeFormat("pt-BR", {
    timeZone: "America/Sao_Paulo",
    day: "2-digit",
    month: "2-digit",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
    hourCycle: "h23",
  }).formatToParts(new Date(iso));
  const part = (type: string) => parts.find((item) => item.type === type)?.value ?? "";
  return `${part("day")}/${part("month")}/${part("year")} ${part("hour")}:${part("minute")}`;
}

async function createCompany(
  page: Page,
  { name, document, kind }: { name: string; document: string; kind: "Fazenda" | "Cerealista" },
): Promise<string> {
  await page.getByRole("textbox", { name: "Nome da companhia" }).fill(name);
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(document);
  await page.getByRole("radio", { name: kind }).check();
  const created = page.waitForResponse(
    (response) => response.url() === `${API_URL}/companies` && response.request().method() === "POST",
  );
  await page.getByRole("main").getByRole("button", { name: "Criar companhia" }).click();
  const response = await created;
  expect(response.status()).toBe(201);
  const body = (await response.json()) as { data: { id: string } };
  await page.waitForURL((url) => !["/companhias/nova", "/"].includes(url.pathname));
  await page.waitForLoadState("load");
  return body.data.id;
}

test("works the companies and the sessions against the real API", async ({
  page,
  playwright,
}) => {
  test.setTimeout(120_000);
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson("account"));
  await logInViaApi(request, person, person.email, "sign_up");

  await page.goto("/companhias");
  await waitForHydration(page);
  await expect(page.getByRole("heading", { name: "Você ainda não tem uma companhia" })).toBeVisible();
  await page.getByRole("link", { name: "Criar companhia" }).click();
  const first = await createCompany(page, {
    name: "Cerealista E2E",
    document: randomAlphanumericCnpj(),
    kind: "Cerealista",
  });
  await expect.poll(() => activeCompanyId(page)).toBe(first);

  await page.goto("/companhia");
  await expect(page.getByRole("heading", { level: 1, name: "Dados da companhia" })).toBeVisible();
  await page.locator("header").getByRole("button", { name: /Cerealista E2E/ }).click();
  await page.getByRole("button", { name: "Criar companhia" }).click();
  await expect(page).toHaveURL(/\/companhias\/nova$/);
  await expect(page.locator("header").getByRole("button", { name: /Cerealista E2E/ })).toBeVisible();
  const second = await createCompany(page, { name: "Fazenda E2E", document: randomCpf(), kind: "Fazenda" });
  await expect.poll(() => activeCompanyId(page)).toBe(second);

  await page.goto("/companhia");
  await expect(page.getByRole("textbox", { name: "Nome da companhia" })).toHaveValue("Fazenda E2E");
  await expect(page.getByText("Dono", { exact: true })).toBeVisible();
  await page.locator("header").getByRole("button", { name: /Fazenda E2E/ }).click();
  await expect(page.getByRole("button", { name: /^Cerealista E2E Cerealista/ })).toBeVisible();
  await page.getByRole("button", { name: /^Cerealista E2E Cerealista/ }).click();
  await expect.poll(() => activeCompanyId(page)).toBe(first);

  await page.goto("/companhia");
  const name = page.getByRole("textbox", { name: "Nome da companhia" });
  await expect(name).toHaveValue("Cerealista E2E");
  await name.fill("Cerealista E2E Renomeada");
  await page.getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByText("Alterações salvas.")).toBeVisible();
  await expect(page.locator("header").getByRole("button", { name: /Cerealista E2E Renomeada/ })).toBeVisible();

  await page.getByRole("button", { name: "Deixar a companhia" }).click();
  const leaving = page.getByRole("alertdialog", { name: "Deixar a companhia Cerealista E2E Renomeada?" });
  await leaving.getByRole("button", { name: "Deixar a companhia" }).click();
  await expect(leaving.getByRole("alert")).toContainText("A companhia precisa ter pelo menos um dono.");
  await expect(leaving.getByRole("alert")).toContainText("Torne outra pessoa dona antes, ou apague a companhia.");
  await expect(leaving.getByRole("button")).toHaveText(["Fechar"]);
  await leaving.getByRole("button", { name: "Fechar" }).click();
  await expect(leaving).toBeHidden();

  await page.goto("/perfil");
  await page.getByRole("button", { name: "Remover minha conta" }).click();
  const removing = page.getByRole("alertdialog", { name: "Remover sua conta?" });
  await removing.getByRole("textbox", { name: "Para confirmar, digite REMOVER" }).fill("remover");
  await removing.getByRole("button", { name: "Remover minha conta" }).click();
  await expect(removing.getByRole("alert")).toContainText("A companhia precisa ter pelo menos um dono.");
  await expect(removing.getByRole("alert")).toContainText(
    "Passe a posse para outra pessoa em Membros, ou remova a companhia em Dados da companhia.",
  );
  await removing.getByRole("button", { name: "Fechar" }).click();

  const other = await playwright.request.newContext({ userAgent: IPHONE });
  const seen = codesSent(person.id, "login");
  const asked = await other.post(`${API_URL}/auth/codes`, { data: { contact: person.phone } });
  expect(asked.status()).toBe(202);
  const created = await other.post(`${API_URL}/auth/sessions`, {
    data: { contact: person.phone, code: await codeFor(person.id, "login", seen) },
  });
  expect(created.status()).toBe(201);

  await page.goto("/perfil/sessoes");
  await expect(page.getByRole("heading", { level: 1, name: "Minhas sessões" })).toBeVisible();
  await expect(page.getByText("Este dispositivo")).toBeVisible();
  const listed = (await (await request.get(`${API_URL}/auth/sessions`)).json()) as {
    data: { current: boolean; created_at: string; expires_at: string }[];
  };
  const mine = listed.data.find((session) => session.current);
  expect(listed.data).toHaveLength(2);
  await expect(page.getByText(brasilia(mine?.created_at ?? "")).first()).toBeVisible();
  await expect(page.getByText(brasilia(mine?.expires_at ?? "")).first()).toBeVisible();
  await expect(page.getByRole("button", { name: "Sair", exact: true })).toBeVisible();
  await page.getByRole("button", { name: "Encerrar a sessão de Safari em iPhone" }).click();
  await expect(page.getByText("Sessão encerrada.")).toBeVisible();
  await expect(page.getByText("Safari em iPhone")).toHaveCount(0);
  await expect(page.getByText("Você só está conectado neste aparelho.")).toBeVisible();
  await other.dispose();

  await page.goto("/companhia");
  await page.getByRole("button", { name: "Remover companhia" }).click();
  const removeFirst = page.getByRole("alertdialog", { name: "Remover a companhia Cerealista E2E Renomeada?" });
  await removeFirst.getByRole("textbox", { name: "Para confirmar, digite o nome da companhia" }).fill("cerealista e2e renomeada");
  const removed = page.waitForResponse(
    (response) => response.url() === `${API_URL}/company` && response.request().method() === "DELETE",
  );
  await removeFirst.getByRole("button", { name: "Remover companhia" }).click();
  expect((await removed).status()).toBe(200);
  await expect.poll(() => activeCompanyId(page)).toBe(second);

  await page.goto("/companhia");
  await expect(page.getByRole("textbox", { name: "Nome da companhia" })).toHaveValue("Fazenda E2E");
  await page.getByRole("button", { name: "Remover companhia" }).click();
  const removeSecond = page.getByRole("alertdialog", { name: "Remover a companhia Fazenda E2E?" });
  await removeSecond.getByRole("textbox", { name: "Para confirmar, digite o nome da companhia" }).fill("Fazenda E2E");
  await removeSecond.getByRole("button", { name: "Remover companhia" }).click();
  await expect(page).toHaveURL(/\/companhias$/);
  await expect(page.getByRole("heading", { name: "Você ainda não tem uma companhia" })).toBeVisible();
  await expect.poll(() => activeCompanyId(page)).toBeNull();

});

test("removes the account of a person with no company and goes to /entrar with the notice", async ({
  page,
}) => {
  test.setTimeout(60_000);
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson("closing"));
  await logInViaApi(request, person, person.email, "sign_up");

  await page.goto("/perfil");
  await waitForHydration(page);
  await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue(person.name);
  await expect(page.getByRole("navigation", { name: "Menu principal" })).toHaveCount(0);
  await page.getByRole("button", { name: "Remover minha conta" }).click();
  const closing = page.getByRole("alertdialog", { name: "Remover sua conta?" });
  await closing.getByRole("textbox", { name: "Para confirmar, digite REMOVER" }).fill("REMOVER");
  await closing.getByRole("button", { name: "Remover minha conta" }).click();

  await expect(page).toHaveURL(/\/entrar\?motivo=conta-removida$/);
  await expect(page.getByRole("status")).toContainText("Sua conta foi removida.");
  await expect.poll(() => activeCompanyId(page)).toBeNull();
  const me = await request.get(`${API_URL}/me`);
  expect(me.status()).toBe(401);
});
