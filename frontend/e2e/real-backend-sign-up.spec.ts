import { expect, test, type Page } from "@playwright/test";

import { randomAlphanumericCnpj, randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, codeFor, logInViaApi, newPerson, registerViaApi, typeCode, waitForAuthLimit } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const WRONG = "Código incorreto ou vencido. Confira os números ou peça um novo código.";

async function fillSignUp(
  page: Page,
  values: { name?: string; document: string; email: string; mobile: string },
) {
  await page.getByRole("textbox", { name: "Nome completo" }).fill(values.name ?? "Pessoa de Teste");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(values.document);
  await page.getByRole("textbox", { name: "E-mail" }).fill(values.email);
  await page.getByRole("textbox", { name: "Celular" }).fill(values.mobile);
}

function registrationOf(page: Page) {
  return page.waitForResponse(
    (response) => response.url() === `${API_URL}/users` && response.request().method() === "POST",
  );
}

test("signs up by e-mail, confirms, and creates a company right away with an alphanumeric CNPJ", async ({
  page,
}) => {
  test.setTimeout(90_000);
  await waitForAuthLimit();
  const person = newPerson("signup");

  await page.goto("/cadastro");
  await waitForHydration(page);
  await fillSignUp(page, { document: person.document, email: person.email, mobile: person.mobile });
  await page.getByRole("radio", { name: "E-mail" }).check();
  await expect(page.getByRole("radio", { name: "E-mail" })).toHaveAccessibleDescription(
    `Enviar para ${person.email}`,
  );
  const registered = registrationOf(page);
  await page.getByRole("button", { name: "Criar conta" }).click();
  const user = (await (await registered).json()) as { data: { id: string; confirmed_at: string | null } };
  expect(user.data.confirmed_at).toBeNull();

  await expect(page).toHaveURL(/\/confirmar$/);
  await expect(page.getByRole("heading", { level: 1, name: "Confirme seu cadastro" })).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();
  await typeCode(page, await codeFor(user.data.id, "sign_up"));

  await expect(page).toHaveURL(/\/companhias$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { name: "Sua conta está pronta" })).toBeVisible();
  await page.getByRole("link", { name: "Criar companhia" }).click();

  const cnpj = randomAlphanumericCnpj();
  await page.getByRole("textbox", { name: "Nome da companhia" }).fill("Cerealista E2E");
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(cnpj.toLowerCase());
  await expect(page.getByRole("textbox", { name: "CPF ou CNPJ" })).toHaveValue(
    `${cnpj.slice(0, 2)}.${cnpj.slice(2, 5)}.${cnpj.slice(5, 8)}/${cnpj.slice(8, 12)}-${cnpj.slice(12)}`,
  );
  await page.getByRole("radio", { name: "Cerealista" }).check();
  const created = page.waitForResponse(
    (response) => response.url() === `${API_URL}/companies` && response.request().method() === "POST",
  );
  await page.getByRole("button", { name: "Criar companhia" }).click();

  const company = (await created).status();
  expect(company).toBe(201);
  await expect(page).toHaveURL(/\/$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { level: 1, name: "Dashboard" })).toBeVisible();
  await page.waitForLoadState("load");
  await expect
    .poll(() => page.evaluate(() => window.localStorage.getItem("active_company_id")))
    .not.toBeNull();
});

test("tells which e-mail, celular, or document is taken, then confirms with the code after wrong tries", async ({
  page,
  playwright,
}) => {
  test.setTimeout(90_000);
  const request = await playwright.request.newContext();
  const owner = await registerViaApi(request, newPerson("taken"));
  await logInViaApi(request, owner, owner.email, "sign_up");
  const otherRequest = await playwright.request.newContext();
  const phoneOwner = await registerViaApi(otherRequest, newPerson("phone"), "whatsapp");
  await logInViaApi(otherRequest, phoneOwner, phoneOwner.phone, "sign_up");
  const fresh = newPerson("fresh");

  await page.goto("/cadastro");
  await waitForHydration(page);
  await fillSignUp(page, { document: fresh.document, email: owner.email, mobile: fresh.mobile });
  await page.getByRole("radio", { name: "E-mail" }).check();
  await page.getByRole("button", { name: "Criar conta" }).click();
  const email = page.getByRole("textbox", { name: "E-mail" });
  await expect(email).toBeFocused();
  await expect(email).toHaveAttribute("aria-invalid", "true");
  await expect(email).toHaveAccessibleDescription(
    /^Este e-mail já está em uso por outra conta\. Se a conta é sua, use Entrar com o contato pelo qual escolheu receber o código\.$/,
  );
  await expect(page.getByRole("link", { name: "Entrar" }).first()).toHaveAttribute("href", "/entrar");

  await email.fill(fresh.email);
  await page.getByRole("textbox", { name: "Celular" }).fill(phoneOwner.mobile);
  await page.getByRole("button", { name: "Criar conta" }).click();
  const phone = page.getByRole("textbox", { name: "Celular" });
  await expect(phone).toBeFocused();
  await expect(phone).toHaveAccessibleDescription(/^Este telefone já está em uso por outra conta\./);

  await phone.fill(fresh.mobile);
  await page.getByRole("textbox", { name: "CPF ou CNPJ" }).fill(owner.document);
  await page.getByRole("button", { name: "Criar conta" }).click();
  const document = page.getByRole("textbox", { name: "CPF ou CNPJ" });
  await expect(document).toBeFocused();
  await expect(document).toHaveAccessibleDescription(/^Este CPF ou CNPJ já está em uso por outra conta\./);

  await document.fill(randomCpf());
  const registered = registrationOf(page);
  await page.getByRole("button", { name: "Criar conta" }).click();
  const user = (await (await registered).json()) as { data: { id: string } };
  await expect(page.getByRole("heading", { level: 1, name: "Confirme seu cadastro" })).toBeVisible();
  const realCode = await codeFor(user.data.id, "sign_up");
  const wrong = realCode === "000000" ? "111111" : "000000";

  const slots = page.getByRole("textbox", { name: "Código de 6 dígitos" });
  for (let attempt = 1; attempt <= 3; attempt += 1) {
    await typeCode(page, wrong);
    await expect(slots).toHaveAccessibleDescription(
      attempt < 3 ? WRONG : `${WRONG} Depois de 5 erros o código deixa de valer. Peça um novo código.`,
    );
    await expect(slots).toHaveValue("");
    await expect(slots).toBeFocused();
  }

  await typeCode(page, realCode);
  await expect(page).toHaveURL(/\/companhias$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { name: "Sua conta está pronta" })).toBeVisible();
  await request.dispose();
});

test("confirms a sign-up from /confirmar opened directly, asking for the contact too", async ({
  page,
  playwright,
}) => {
  test.setTimeout(90_000);
  await waitForAuthLimit();
  const person = newPerson("reload");
  const request = await playwright.request.newContext();
  const created = await request.post(`${API_URL}/users`, {
    data: {
      name: person.name,
      document: person.document,
      email: person.email,
      phone: person.phone,
      confirmation_channel: "email",
    },
  });
  expect(created.status()).toBe(201);
  const userId = ((await created.json()) as { data: { id: string } }).data.id;

  await page.goto("/confirmar");
  await waitForHydration(page);
  await expect(page.getByRole("heading", { level: 1, name: "Digite o código" })).toBeVisible();
  await expect(page.getByRole("textbox", { name: "E-mail ou celular" })).toBeFocused();
  await page.getByRole("textbox", { name: "E-mail ou celular" }).fill(person.email);
  await typeCode(page, await codeFor(userId, "sign_up"));

  await expect(page).toHaveURL(/\/companhias$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { name: "Sua conta está pronta" })).toBeVisible();
  await request.dispose();
});
