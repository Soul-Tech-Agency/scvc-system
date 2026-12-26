import { expect, test, type Locator, type Page } from "@playwright/test";

import { ANA, JOAO, ME_ID, PEDRO, aSummary, aTask, anArea } from "@/features/tasks/test/factories";
import { aPartner, aSession, aUser, errorBody, pageOf } from "@/test/factories";

import { SHORT, open as openCommerce } from "./finance-commerce-world";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";
import { openAs as openWeighing } from "./weighing-mock";

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

async function mark(locator: Locator) {
  await locator.evaluate((element) => {
    (element as unknown as { qaProbe?: boolean }).qaProbe = true;
  });
}

async function sameInstance(locator: Locator): Promise<boolean> {
  return locator.evaluate((element) => (element as unknown as { qaProbe?: boolean }).qaProbe === true);
}

async function pickFirstFilter(page: Page) {
  const before = page.url();
  const bar = page.getByRole("group", { name: "Filtros da lista" });
  await bar.getByRole("combobox").first().click();
  await page.getByRole("option").nth(1).click();
  await page.keyboard.press("Escape");
  await expect.poll(() => page.url()).not.toBe(before);
}

type ListCase = {
  name: string;
  open: (page: Page) => Promise<void>;
  box: string;
  text: string;
  submit?: boolean;
};

const lists: ListCase[] = [
  {
    name: "partners",
    box: "Buscar parceiros",
    text: "alfa",
    open: async (page) => {
      await storeActiveCompany(page, owner.id);
      await mockApi(page, {
        ...signedIn(),
        "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ id: "p1", name: "Alfa Grãos" })], 20) }),
      });
      await page.goto("/parceiros");
      await waitForHydration(page);
    },
  },
  {
    name: "tasks",
    box: "Buscar tarefas",
    text: "lâmpada",
    open: async (page) => {
      await storeActiveCompany(page, owner.id);
      await mockApi(page, {
        ...signedIn({ user: aUser({ name: "Ana Souza" }) }),
        "GET /areas": () => ({ status: 200, body: pageOf([anArea()]) }),
        "GET /sectors": () => ({ status: 200, body: pageOf([]) }),
        "GET /member-names": () => ({ status: 200, body: pageOf([{ user_id: JOAO.user_id, name: JOAO.name ?? "" }]) }),
        "GET /tasks/summary": () => ({ status: 200, body: { data: aSummary() } }),
        "GET /tasks": () => ({ status: 200, body: pageOf([aTask({ title: "Trocar lâmpada" })], 20) }),
      });
      await page.goto("/tarefas");
      await waitForHydration(page);
    },
  },
  {
    name: "tickets",
    box: "Buscar tickets",
    text: "48209",
    open: async (page) => {
      await openWeighing(page, "/balanca/tickets");
    },
  },
  {
    name: "contracts",
    box: "Buscar contratos pelo número",
    text: "004/2026",
    submit: true,
    open: async (page) => {
      await openCommerce(page, "/comercial/contratos", SHORT);
    },
  },
];

test.describe("FreshPage keeps the page on URL-only updates", () => {
  for (const list of lists) {
    test(`${list.name}: typing in the search keeps focus, text and the same page instance`, async ({ page }) => {
      await list.open(page);
      const box = page.getByRole("textbox", { name: list.box });
      await expect(box).toBeVisible();
      await mark(box);
      const before = page.url();

      await box.click();
      await box.pressSequentially(list.text, { delay: 80 });
      if (list.submit) await box.press("Enter");

      await expect.poll(() => page.url()).not.toBe(before);
      await expect(box).toBeFocused();
      await expect(box).toHaveValue(list.text);
      expect(await sameInstance(box)).toBe(true);
    });

    test(`${list.name}: changing a filter keeps the typed search and the same page instance`, async ({ page }) => {
      test.skip(isPhone(page), "the phone filters live in a sheet; the search case covers the phone");
      await list.open(page);
      const box = page.getByRole("textbox", { name: list.box });
      await expect(box).toBeVisible();
      await mark(box);

      await pickFirstFilter(page);

      expect(await sameInstance(box)).toBe(true);
    });
  }
});

function taskApi() {
  const created = aTask({ id: "new-task", title: "Trocar lâmpada da moega", responsibles: [JOAO] });
  return {
    ...signedIn({ user: aUser({ id: ME_ID, name: "Ana Souza" }) }),
    "GET /areas": () => ({ status: 200, body: pageOf([anArea()]) }),
    "GET /areas/*": () => ({ status: 200, body: { data: anArea() } }),
    "GET /sectors": () => ({ status: 200, body: pageOf([]) }),
    "GET /member-names": () => ({
      status: 200,
      body: pageOf([ANA, JOAO, PEDRO].map((person) => ({ user_id: person.user_id, name: person.name ?? "" }))),
    }),
    "GET /tasks/summary": () => ({ status: 200, body: { data: aSummary() } }),
    "GET /tasks": () => ({ status: 200, body: pageOf([created], 20) }),
  };
}

test("a StepForm moving steps through the URL keeps what was typed, also on browser back", async ({ page }) => {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, taskApi());
  await page.goto("/tarefas/nova");
  await waitForHydration(page);

  const title = page.getByRole("textbox", { name: "Tarefa" });
  await title.fill("Trocar lâmpada da moega");
  const heading = page.getByRole("heading", { level: 1 });
  await mark(heading);
  await page.getByRole("button", { name: "Continuar" }).click();
  await expect(page).toHaveURL(/etapa=2/);
  await expect(page.getByRole("combobox", { name: "Responsáveis" })).toBeVisible();

  await page.goBack();

  await expect(page).not.toHaveURL(/etapa=2/);
  await expect(title).toHaveValue("Trocar lâmpada da moega");
  expect(await sameInstance(heading)).toBe(true);
});

test("back then forward to a create form restores what was typed", async ({ page }) => {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, taskApi());
  await page.goto("/tarefas");
  await waitForHydration(page);
  await page.getByRole("link", { name: "Nova tarefa" }).first().click();
  await expect(page).toHaveURL(/\/tarefas\/nova$/);
  await page.getByRole("textbox", { name: "Tarefa" }).fill("Trocar lâmpada da moega");

  await page.goBack();
  await expect(page).toHaveURL(/\/tarefas$/);
  await page.goForward();

  await expect(page).toHaveURL(/\/tarefas\/nova$/);
  await expect(page.getByRole("textbox", { name: "Tarefa" })).toHaveValue("Trocar lâmpada da moega");
});

async function signInThenOut(page: Page) {
  let loggedIn = false;
  const sessions: string[] = [];
  const handlers = signedIn();
  const lost = () => ({
    status: 401,
    body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar."),
  });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...handlers,
    "GET /me": (request, params) => (loggedIn ? handlers["GET /me"](request, params) : lost()),
    "GET /companies": (request, params) => (loggedIn ? handlers["GET /companies"](request, params) : lost()),
    "GET /company": (request, params) => (loggedIn ? handlers["GET /company"](request, params) : lost()),
    "POST /auth/codes": () => ({ status: 202, body: { data: { status: "accepted" } } }),
    "POST /auth/sessions": (request) => {
      sessions.push((request.postDataJSON() as { contact: string }).contact);
      loggedIn = true;
      return { status: 201, body: { data: aSession() } };
    },
    "DELETE /auth/sessions/current": () => {
      loggedIn = false;
      return { status: 200, body: { data: aSession() } };
    },
  });

  await page.goto("/entrar?retorno=%2Fperfil");
  await waitForHydration(page);
  await page.getByRole("textbox", { name: "E-mail ou celular" }).fill("ana@fazenda.com.br");
  await page.getByRole("button", { name: "Receber código" }).click();
  await expect(page).toHaveURL(/\/confirmar/);
  await expect(page.getByText(/ana@fazenda\.com\.br/)).toBeVisible();
  await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("012345");
  await expect(page).toHaveURL(/\/perfil$/, { timeout: 15_000 });
  await expect(page.getByRole("heading", { level: 1, name: "Meu perfil" })).toBeVisible();

  await page.locator("header").getByRole("button", { name: /Lauro/ }).last().click();
  await page.getByRole("menuitem", { name: "Sair" }).click();
  await expect(page).toHaveURL(/\/entrar$/);
  return sessions;
}

test.describe("public sign-in pages after a sign-out", () => {
  test("Entrar opens empty for the next person on the same tab", async ({ page }) => {
    await signInThenOut(page);

    await expect(page.getByRole("textbox", { name: "E-mail ou celular" })).toHaveValue("");
  });

  test("the next person's code is confirmed for their own contact", async ({ page }) => {
    const sessions = await signInThenOut(page);

    await page.getByRole("textbox", { name: "E-mail ou celular" }).fill("bruno@fazenda.com.br");
    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page).toHaveURL(/\/confirmar/);
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toHaveValue("");
    await expect(page.getByText(/bruno@fazenda\.com\.br/)).toBeVisible();
    await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("654321");

    await expect.poll(() => sessions).toEqual(["ana@fazenda.com.br", "bruno@fazenda.com.br"]);
  });
});
