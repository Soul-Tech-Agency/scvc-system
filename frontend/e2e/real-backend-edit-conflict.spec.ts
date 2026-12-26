import { expect, test, type APIRequestContext, type Browser, type Page } from "@playwright/test";

import { randomCpf } from "./support/documents";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG, logInViaApi, newPerson, registerViaApi } from "./support/real-backend";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";

type Session = { page: Page; request: APIRequestContext; companyId: string };
type Caller = { request: APIRequestContext; companyId?: string };
type Json = Record<string, unknown>;

async function call(session: Caller, method: "get" | "post", path: string, data?: unknown) {
  const headers: Record<string, string> = { Origin: ORIGIN };
  if (session.companyId) headers["X-Company-Id"] = session.companyId;
  const response = await session.request[method](`${API_URL}${path}`, { headers, data });
  const text = await response.text();
  return { status: response.status(), text, data: (text ? (JSON.parse(text) as { data: Json }).data : {}) as Json };
}

const notYetConfirmed = ({ status, text }: { status: number; text: string }) =>
  status === 403 || (status === 422 && text.includes('"user_not_found"'));

async function created(session: Caller, path: string, data: unknown): Promise<string> {
  let answer = await call(session, "post", path, data);
  for (let attempt = 1; notYetConfirmed(answer) && attempt < 10; attempt += 1) {
    await new Promise((resolve) => setTimeout(resolve, 500));
    answer = await call(session, "post", path, data);
  }
  expect(answer.status, `${path}: ${answer.text}`).toBe(201);
  return answer.data.id as string;
}

async function enterCompany(page: Page, companyId: string) {
  await page.context().addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, companyId);
}

async function owner(page: Page): Promise<Session> {
  const request = page.context().request;
  const person = await registerViaApi(request, newPerson("conflito"));
  await logInViaApi(request, person, person.email, "sign_up");
  const companyId = await created({ request }, "/companies", {
    name: "Cerealista Conflito",
    document: randomCpf(),
    kind: "grain_merchant",
  });
  await enterCompany(page, companyId);
  return { page, request, companyId };
}

const strings = (value: unknown) => [...(value as string[])].sort();
const box = (page: Page, name: string) => page.getByRole("checkbox", { name, exact: true });
const save = (page: Page) => page.getByRole("button", { name: "Salvar", exact: true }).click();

async function setup(page: Page, browser: Browser) {
  const a = await owner(page);
  const options = { locale: "pt-BR", timezoneId: "America/Sao_Paulo" };
  const [bContext, cContext] = [await browser.newContext(options), await browser.newContext(options)];
  const second = await registerViaApi(bContext.request, newPerson("dono"));
  const third = await registerViaApi(cContext.request, newPerson("membro"));
  await logInViaApi(bContext.request, second, second.email, "sign_up");
  await logInViaApi(cContext.request, third, third.email, "sign_up");
  await created(a, "/members", { contact: second.email, role: "owner" });
  const b = await bContext.newPage();
  await enterCompany(b, a.companyId);
  return { a, b, third };
}

async function openBoth(a: Page, b: Page, path: string) {
  for (const page of [a, b]) {
    await page.goto(path);
    await waitForHydration(page);
    await expect(box(page, "Ver Parceiros")).toBeChecked();
  }
}

async function refused(page: Page) {
  const alert = page.getByRole("alert").filter({ has: page.getByRole("button", { name: "Atualizar" }) });
  await expect(alert).toContainText("alterado por outra pessoa");
}

test.describe("Editing what someone else has just changed", () => {
  test.setTimeout(150_000);

  for (const promote of [false, true]) {
    test(`a member ${promote ? "made an owner" : "given a permission"} by one owner is not overwritten by another`, async ({ page, browser }) => {
      const { a, b, third } = await setup(page, browser);
      const id = await created(a, "/members", { contact: third.email, role: "restricted", permissions: ["partner:read"] });
      const state = async () => {
        const { role, permissions } = (await call(a, "get", `/members/${id}`)).data;
        return { role, permissions: strings(permissions) };
      };
      await openBoth(page, b, `/membros/${id}`);

      if (promote) await b.getByRole("radio", { name: /^Dono/ }).click();
      else await box(b, "Ver Tickets").click();
      await save(b);
      await expect(b).toHaveURL(/\/membros$/);
      const afterB = await state();

      await box(page, "Ver Produtos").click();
      await save(page);
      await refused(page);
      expect(await state()).toEqual(afterB);

      await page.getByRole("button", { name: "Atualizar" }).click();
      if (promote) {
        await expect(page.getByRole("radio", { name: /^Dono/ })).toBeChecked();
        await page.getByRole("radio", { name: /^Restringido/ }).click();
      } else {
        await expect(box(page, "Ver Tickets")).toBeChecked();
        await expect(box(page, "Ver Produtos")).not.toBeChecked();
      }
      await box(page, "Ver Produtos").click();
      await save(page);
      await expect(page).toHaveURL(/\/membros$/);
      expect(await state()).toEqual({
        role: "restricted",
        permissions: promote ? ["product:read"] : ["partner:read", "product:read", "ticket:read"],
      });
    });
  }

  test("an integration key changed by one owner is not overwritten by another", async ({ page, browser }) => {
    const { a, b } = await setup(page, browser);
    const made = await call(a, "post", "/integration-keys", { name: "Balança", permissions: ["partner:read"] });
    expect(made.status, made.text).toBe(201);
    const id = made.data.id as string;
    const state = async () => {
      const { name, permissions } = (await call(a, "get", `/integration-keys/${id}`)).data;
      return { name, permissions: strings(permissions) };
    };
    await openBoth(page, b, `/chaves-de-integracao/${id}`);

    await b.getByRole("textbox", { name: "Nome da chave" }).fill("ERP");
    await box(b, "Ver Tickets").click();
    await save(b);
    await expect(b).toHaveURL(/\/chaves-de-integracao$/);
    const afterB = await state();

    await box(page, "Ver Produtos").click();
    await save(page);
    await refused(page);
    expect(await state()).toEqual(afterB);

    await page.getByRole("button", { name: "Atualizar" }).click();
    await expect(page.getByRole("textbox", { name: "Nome da chave" })).toHaveValue("ERP");
    await expect(box(page, "Ver Tickets")).toBeChecked();
    await expect(box(page, "Ver Produtos")).not.toBeChecked();
    await box(page, "Ver Produtos").click();
    await save(page);
    await expect(page).toHaveURL(/\/chaves-de-integracao$/);
    expect(await state()).toEqual({ name: "ERP", permissions: ["partner:read", "product:read", "ticket:read"] });
  });
});
