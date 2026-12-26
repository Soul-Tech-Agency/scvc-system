import { expect, test, type Page, type Request } from "@playwright/test";

import {
  DEBIT_CARD_ID,
  PARTNER_ID,
  TITLE_ID,
  aCategory,
  aDebitCard,
  aSettlement,
  aTitle,
  anAccount,
  anInstallment,
} from "@/features/finance/test/factories";
import { aCompany, aPartner, aSession, errorBody, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany, type Handler, type Reply } from "./support/mock-api";
import { checkTheCompanyLater } from "./support/session-ends";

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
const TITLE_SAVED = "Conta a pagar registrada.";
const NEW_TITLE = `/financeiro/contas-a-pagar/nova?parceiro=${PARTNER_ID}`;
const TITLE = `/financeiro/contas-a-pagar/${TITLE_ID}`;
const TOTAL = 184_000;
const DRAFT = "rascunho:u1:c1:parceiro";

const other = aCompany({ id: "c9", name: "Cerealista Rio Claro", document: "11222333000181" });
const card = aDebitCard();

type Saved = { company: string; body: Record<string, unknown> };

async function openPage(page: Page, path: string) {
  const saved = new Map<string, Saved>();
  let open = true;
  let version = 3;
  let holding = false;
  let answer: (lost: boolean) => void = () => {};
  const answered = new Promise<boolean>((resolve) => (answer = resolve));

  const save = (request: Request, data: unknown): Reply => {
    const key = request.headers()["idempotency-key"] ?? "";
    const company = request.headers()["x-company-id"] ?? "";
    const body = request.postDataJSON() as Record<string, unknown>;
    const earlier = saved.get(key);
    if (!earlier) {
      saved.set(key, { company, body });
      version += 1;
      return { status: 201, body: { data } };
    }
    return JSON.stringify(earlier) === JSON.stringify({ company, body })
      ? { status: 200, body: { data } }
      : { status: 422, body: errorBody("idempotency_key_reused", REUSED) };
  };
  const whileOpen =
    (handler: Handler): Handler =>
    (request, params) =>
      open
        ? handler(request, params)
        : { status: 401, body: errorBody("unauthenticated", "Sua sessão terminou. Entre de novo para continuar.") };
  const signed = signedIn({ companies: [owner, other] });
  const partner = aPartner({ id: PARTNER_ID, name: "CPFL" });
  const title = () =>
    aTitle({ version, installments: [anInstallment({ amount: TOTAL, settled: 0, open: TOTAL })] });

  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signed,
    "GET /me": whileOpen(signed["GET /me"]),
    "GET /companies": whileOpen(signed["GET /companies"]),
    "GET /company": whileOpen(signed["GET /company"]),
    "POST /auth/codes": () => ({ status: 202, body: { data: { status: "accepted" } } }),
    "POST /auth/sessions": () => {
      open = true;
      return { status: 201, body: { data: aSession() } };
    },
    "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
    "GET /accounts/*": () => ({ status: 200, body: { data: anAccount() } }),
    "GET /cards": () => ({ status: 200, body: pageOf([card]) }),
    "GET /cards/*": () => ({ status: 200, body: { data: card } }),
    "GET /offered-accounts": () => ({ status: 200, body: pageOf([]) }),
    "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
    "GET /categories/*": () => ({ status: 200, body: { data: aCategory() } }),
    "GET /partners": () => ({ status: 200, body: pageOf([partner]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: partner } }),
    "GET /titles/*": () => ({ status: 200, body: { data: title() } }),
    "POST /titles": whileOpen((request) => save(request, aTitle())),
    "POST /settlements": whileOpen((request) =>
      save(request, aSettlement({ card: { id: card.id, kind: "debit", name: card.name } })),
    ),
  });
  await page.route(/\/(titles|settlements)$/, async (route) => {
    const request = route.request();
    if (request.method() !== "POST" || !holding) {
      await route.fallback();
      return;
    }
    holding = false;
    const reply = save(request, aTitle());
    if (await answered) {
      await route.abort("connectionreset");
      return;
    }
    await route.fulfill({
      status: reply.status,
      headers: {
        "access-control-allow-origin": request.headers().origin ?? "",
        "access-control-allow-credentials": "true",
        "content-type": "application/json",
      },
      body: JSON.stringify(reply.body),
    });
  });
  page.on("dialog", (dialog) => void dialog.accept());
  await page.goto(path);
  await waitForHydration(page);
  return {
    saved,
    holdTheNextSave: () => {
      holding = true;
    },
    answer: (how: "lost" | "saved") => answer(how === "lost"),
    endTheSession: async () => {
      open = false;
      await checkTheCompanyLater(page);
      await expect(page).toHaveURL(/\/entrar\?retorno=.*motivo=sessao$/);
    },
  };
}

type World = Awaited<ReturnType<typeof openPage>>;

async function fillTitle(page: Page) {
  await expect(page.getByRole("combobox", { name: "Pagar a (opcional)" })).toContainText("CPFL");
  await page.getByRole("textbox", { name: "Descrição" }).fill("Energia de setembro");
  await page.getByRole("combobox", { name: "Categoria" }).click();
  await page.getByRole("option", { name: "Energia" }).click();
  await page.getByRole("textbox", { name: "Valor total" }).fill("1.840,00");
}

const registerTitle = (page: Page) => page.getByRole("button", { name: "Registrar conta a pagar" }).click();

async function payWithCard(page: Page) {
  await page.getByRole("button", { name: "Dar baixa", exact: true }).first().click();
  const dialog = page.getByRole("dialog", { name: "Dar baixa em Energia de setembro" });
  await dialog.getByRole("combobox", { name: "Pagar com" }).click();
  await page.getByRole("option", { name: /^Cartão da oficina/ }).click();
  await dialog.getByRole("textbox", { name: "Valor pago" }).fill("500,00");
  await dialog.getByRole("button", { name: "Dar baixa", exact: true }).click();
}

async function sendAndWait(page: Page, world: World, send: () => Promise<void>) {
  world.holdTheNextSave();
  await send();
  await expect.poll(() => world.saved.size).toBe(1);
}

async function signInAgain(page: Page) {
  await waitForHydration(page);
  await page.getByRole("textbox", { name: "E-mail ou celular" }).fill("ana@fazenda.com.br");
  await page.getByRole("button", { name: "Receber código" }).click();
  await page.getByRole("textbox", { name: "Código de 6 dígitos" }).fill("012345");
}

async function changeCompany(page: Page, from: string, to: string) {
  await page.locator("header").getByRole("button", { name: new RegExp(from) }).click();
  await page.getByRole("button", { name: new RegExp(`^${to}`) }).click();
  await expect(page.locator("header").getByRole("button", { name: new RegExp(to) })).toBeVisible();
  await expect(page).toHaveURL(/\/$/);
}

function keptInTab(page: Page): Promise<string[]> {
  return page.evaluate(() =>
    Object.keys(window.sessionStorage).filter((name) => /^(rascunho|chave_envio):/.test(name)),
  );
}

const alertWith = (page: Page, text: string) => page.getByRole("alert").filter({ hasText: text });

test.describe("A session that ends while a register waits for its answer", () => {
  test("saves one conta when the answer is lost and the member signs in and sends it again", async ({ page }) => {
    const world = await openPage(page, NEW_TITLE);
    await fillTitle(page);
    await sendAndWait(page, world, () => registerTitle(page));
    await world.endTheSession();
    world.answer("lost");
    await expect(page.getByText(LOST)).toBeVisible();

    await signInAgain(page);
    await expect(page).toHaveURL(/\/financeiro\/contas-a-pagar\/nova/);
    await fillTitle(page);
    await registerTitle(page);
    await expect(alertWith(page, ALREADY_SAVED)).toBeFocused();
    expect(world.saved.size).toBe(1);
  });

  test("tells on the sign-in page that the conta was saved, and stays there", async ({ page }) => {
    const world = await openPage(page, NEW_TITLE);
    await fillTitle(page);
    await sendAndWait(page, world, () => registerTitle(page));
    await world.endTheSession();
    world.answer("saved");

    await expect(page.getByText(TITLE_SAVED)).toBeVisible();
    await expect(page).toHaveURL(/\/entrar\?retorno=/);
    expect(await keptInTab(page)).toEqual([]);
  });

  test("pays once with the card when the baixa is sent again after signing in", async ({ page }) => {
    const world = await openPage(page, TITLE);
    await sendAndWait(page, world, () => payWithCard(page));
    await world.endTheSession();
    await expect(page.getByRole("dialog")).toHaveCount(0);
    world.answer("lost");
    await expect(page.getByText(LOST)).toBeVisible();

    await signInAgain(page);
    await expect(page).toHaveURL(new RegExp(`${TITLE}$`));
    await payWithCard(page);
    await expect(alertWith(page, REUSED)).toBeFocused();
    expect([...world.saved.values()]).toMatchObject([
      { company: owner.id, body: { card_id: DEBIT_CARD_ID, account_id: card.bank_account_id, amount: 50_000 } },
    ]);
  });
});

test.describe("What a tab keeps after the member signs out", () => {
  const signOut = async (page: Page) => {
    await page.evaluate((name) => window.sessionStorage.setItem(name, "{}"), DRAFT);
    expect(await keptInTab(page)).toHaveLength(2);
    await page.getByRole("button", { name: "Lauro" }).click();
    await page.getByRole("menuitem", { name: "Sair", exact: true }).click();
    await expect(page).toHaveURL(/\/entrar$/);
  };

  test("is neither the draft nor the pending key of a lost answer", async ({ page }) => {
    const world = await openPage(page, NEW_TITLE);
    await fillTitle(page);
    await sendAndWait(page, world, () => registerTitle(page));
    world.answer("lost");
    await expect(alertWith(page, LOST)).toBeFocused();

    await signOut(page);
    expect(await keptInTab(page)).toEqual([]);
  });

  for (const how of ["lost", "saved"] as const) {
    test(`is nothing of a register whose answer is ${how} after that`, async ({ page }) => {
      const world = await openPage(page, NEW_TITLE);
      await fillTitle(page);
      await sendAndWait(page, world, () => registerTitle(page));

      await signOut(page);
      const isRegister = (request: Request) => request.url().endsWith("/titles");
      const ended =
        how === "lost"
          ? page.waitForEvent("requestfailed", isRegister)
          : page.waitForEvent("requestfinished", isRegister);
      world.answer(how);
      await ended;
      await page.waitForTimeout(500);
      expect(await keptInTab(page)).toEqual([]);
      expect(await page.getByText(how === "lost" ? LOST : TITLE_SAVED).count()).toBe(0);
    });
  }
});

test("a change of company keeps the pending key for the company that was left", async ({ page }) => {
  const world = await openPage(page, NEW_TITLE);
  await fillTitle(page);
  await sendAndWait(page, world, () => registerTitle(page));
  world.answer("lost");
  await expect(alertWith(page, LOST)).toBeFocused();

  await changeCompany(page, owner.name, other.name);
  await page.goto(NEW_TITLE);
  await fillTitle(page);
  await registerTitle(page);
  await expect(page.getByText(TITLE_SAVED)).toBeVisible();
  await page.waitForURL(`**${TITLE}`);

  await changeCompany(page, other.name, owner.name);
  await page.goto(NEW_TITLE);
  await fillTitle(page);
  await registerTitle(page);
  await expect(alertWith(page, ALREADY_SAVED)).toBeFocused();
  expect([...world.saved.values()].map(({ company }) => company)).toEqual([owner.id, other.id]);
});
