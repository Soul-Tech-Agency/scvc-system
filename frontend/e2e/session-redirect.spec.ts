import { expect, test, type Locator, type Page, type Request } from "@playwright/test";

import { sacks } from "@/features/finance/test/factories";
import { aCompany, aPartner, aSession, pageOf } from "@/test/factories";

import { COMMISSION_TOTALS, baseWithBrokerage, commissionRows, continueTo, walkToDelivery } from "./finance-brokerage-world";
import { SHORT, errorBody, worldOf } from "./finance-commerce-world";
import { holdAddress, prepareHeldAddress, releaseAddress } from "./support/held-address";
import { waitForHydration } from "./support/hydration";
import { farm, mockApi, owner, storeActiveCompany, type Handler, type Handlers } from "./support/mock-api";
import { checkTheCompanyLater, sessionEndsOnUnauthorized } from "./support/session-ends";

const SIGN_IN = "/entrar";
const PICKER = "/companhias";
const LIST = "/financeiro/comissoes";
const LOST_TEXT = "Sua sessão terminou. Entre de novo para continuar.";
const LEAVES_WITHIN = 1_000;

const smaller = aCompany({ id: "c9", name: "Cerealista Rio Claro", document: "11222333000181" });

const lost = () => ({ status: 401, body: errorBody("unauthenticated", LOST_TEXT) });

async function openHeld(page: Page, path: string, target: string, extra: Handlers) {
  const world = worldOf(SHORT);
  const arrivals: string[] = [];
  const late: string[] = [];
  let holding = false;
  let land = () => {};
  const landed = new Promise<void>((resolve) => (land = resolve));
  let leave = () => {};
  const leaving = new Promise<void>((resolve) => (leave = resolve));
  let sent = 0;

  await prepareHeldAddress(page);
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, sessionEndsOnUnauthorized(baseWithBrokerage(world, extra)));
  await page.route(
    (url) => url.pathname === target,
    async (route) => {
      if (holding) {
        leave();
        await landed;
        late.push(...calls.slice(sent));
      }
      await route.continue();
    },
  );
  page.on("framenavigated", (frame) => {
    const url = new URL(frame.url());
    if (frame === page.mainFrame() && url.pathname === target) arrivals.push(`${url.pathname}${url.search}`);
  });
  await page.goto(path);
  await waitForHydration(page);

  return {
    world,
    arrivals,
    late,
    leaving,
    holdTheNextPage: () => {
      holding = true;
    },
    hold: async () => {
      holding = true;
      await holdAddress(page);
    },
    letTheAddressLand: async () => {
      await page.waitForTimeout(LEAVES_WITHIN);
      sent = calls.length;
      await releaseAddress(page);
      land();
    },
  };
}

function commissionPages(third: Handler): Handlers {
  return {
    "GET /commissions": (request, params) =>
      new URL(request.url()).searchParams.get("page") === "3"
        ? third(request, params)
        : {
            status: 200,
            body: {
              data: commissionRows(worldOf(SHORT)),
              meta: { page: 1, per_page: 20, total: 80, totals: COMMISSION_TOTALS },
            },
          },
  };
}

async function goToThirdPage(page: Page, hold: () => Promise<void>): Promise<void> {
  const next = page.getByRole("button", { name: "Ir para a próxima página" });
  await expect(next).toBeEnabled();
  await hold();
  await next.click();
  await expect(page).toHaveURL(/[?&]pagina=2$/);
  await next.click();
}

async function goToLastStep(page: Page, harvest: string, hold: () => Promise<void>): Promise<void> {
  await walkToDelivery(page, harvest);
  await hold();
  await page.getByRole("button", { name: "Voltar", exact: true }).click();
  await expect(page.getByRole("heading", { level: 2, name: "Troca por insumos (opcional)" })).toBeVisible();
  await continueTo(page, "Entrega");
  await continueTo(page, "Corretor e classificação (opcional)");
}

const NEW_CONTRACT = "/comercial/contratos/novo?tipo=sale";

const signOut = async (page: Page) => {
  await page.getByRole("button", { name: "Luan" }).click();
  await page.getByRole("menuitem", { name: "Sair", exact: true }).click();
};

async function actIfThere(control: Locator, act: () => Promise<void>): Promise<boolean> {
  const there = (await control.count()) > 0;
  if (there) await act();
  return there;
}

function draftQuantities(page: Page): Promise<number[]> {
  return page.evaluate(() =>
    Object.entries(window.sessionStorage)
      .filter(([key]) => key.startsWith("rascunho:"))
      .map(([, draft]) => JSON.parse(draft).values.quantity),
  );
}

const emptyPage = () => ({ status: 200, body: { data: [], meta: { page: 3, per_page: 20, total: 80, totals: COMMISSION_TOTALS } } });

test.describe("The page always reaches the sign-in when the session ends", () => {
  test("from a form whose step is still going to the address", async ({ page }) => {
    test.slow();
    const { world, arrivals, late, hold, letTheAddressLand } = await openHeld(
      page,
      "/comercial/contratos/novo?tipo=sale",
      SIGN_IN,
      { "POST /contracts": lost },
    );
    await goToLastStep(page, world.harvest.name, hold);
    await page.getByRole("button", { name: "Cadastrar contrato" }).click();
    await letTheAddressLand();
    await expect(page).toHaveURL(
      /\/entrar\?retorno=%2Fcomercial%2Fcontratos%2Fnovo%3Ftipo%3Dsale%26etapa%3D6&motivo=sessao$/,
    );
    await expect(page.getByText(LOST_TEXT)).toBeVisible();
    expect(arrivals).toHaveLength(1);
    expect(late).toEqual(["POST /contracts"]);
    expect(await draftQuantities(page)).toEqual([sacks(500)]);
  });

  test("from a list whose page is still going to the address", async ({ page }) => {
    const { arrivals, late, hold, letTheAddressLand } = await openHeld(
      page,
      `${LIST}?situacao=pending`,
      SIGN_IN,
      commissionPages(lost),
    );
    const answer = page.waitForResponse((response) => response.status() === 401);
    await goToThirdPage(page, hold);
    await answer;
    await letTheAddressLand();
    await expect(page).toHaveURL(
      /\/entrar\?retorno=%2Ffinanceiro%2Fcomissoes%3Fsituacao%3Dpending%26pagina%3D3&motivo=sessao$/,
    );
    await expect(page.getByText(LOST_TEXT)).toBeVisible();
    expect(arrivals).toHaveLength(1);
    expect(late).toEqual([]);
  });

  test("when the member signs out while the page is still going to the address", async ({ page }) => {
    const { arrivals, late, hold, letTheAddressLand } = await openHeld(page, "/perfil/sessoes", SIGN_IN, {
      "GET /auth/sessions": () => ({
        status: 200,
        body: { ...pageOf([aSession()]), meta: { page: 1, per_page: 100, total: 400 } },
      }),
    });
    await goToThirdPage(page, hold);
    await page.getByRole("button", { name: "Sair de todos os dispositivos" }).click();
    const answer = page.waitForResponse((response) => response.request().method() === "DELETE");
    await page.getByRole("button", { name: "Sair de todos", exact: true }).click();
    await answer;
    await letTheAddressLand();
    await expect(page).toHaveURL(/\/entrar$/);
    expect(arrivals).toHaveLength(1);
    expect(late).toEqual([]);
  });

  test("with the draft holding what was typed just before", async ({ page }) => {
    test.slow();
    const { world, hold, letTheAddressLand } = await openHeld(page, NEW_CONTRACT, SIGN_IN, { "POST /contracts": lost });
    await walkToDelivery(page, world.harvest.name);
    await hold();
    const back = page.getByRole("button", { name: "Voltar", exact: true });
    for (const step of ["Troca por insumos (opcional)", "Pagamento", "Quantidade e preço"]) {
      await back.click();
      await expect(page.getByRole("heading", { level: 2, name: step })).toBeVisible();
    }
    await page.getByRole("textbox", { name: "Quantidade" }).fill("777");
    for (const step of ["Pagamento", "Troca por insumos (opcional)", "Entrega", "Corretor e classificação (opcional)"]) {
      await continueTo(page, step);
    }
    await page.getByRole("button", { name: "Cadastrar contrato" }).click();
    await letTheAddressLand();
    await expect(page).toHaveURL(/\/entrar\?retorno=/);
    expect(await draftQuantities(page)).toEqual([sacks(777)]);
  });

  for (const ending of ["the session is lost", "the member signs out"] as const) {
    const lostSession = ending === "the session is lost";

    test(`from a list when a search follows and ${ending}`, async ({ page }) => {
      const { arrivals, leaving, holdTheNextPage, letTheAddressLand } = await openHeld(page, "/parceiros", SIGN_IN, {
        "GET /partners": (request) =>
          new URL(request.url()).searchParams.get("page") === "2"
            ? lost()
            : { status: 200, body: { ...pageOf([aPartner()]), meta: { page: 1, per_page: 20, total: 80 } } },
      });
      const next = page.getByRole("button", { name: "Ir para a próxima página" });
      const search = page.getByRole("textbox", { name: "Buscar parceiros" });
      await expect(next).toBeEnabled();
      await expect(search).toBeVisible();
      holdTheNextPage();
      await (lostSession ? next.click() : signOut(page));
      await leaving;
      const there = await actIfThere(search, () => search.fill("ana"));
      await letTheAddressLand();
      await expect(page).toHaveURL(lostSession ? /\/entrar\?retorno=%2Fparceiros%3Fpagina%3D2&motivo=sessao$/ : /\/entrar$/);
      expect(arrivals).toHaveLength(1);
      expect(there).toBe(false);
    });

    test(`from a form when a step change follows and ${ending}`, async ({ page }) => {
      test.slow();
      const { world, arrivals, leaving, holdTheNextPage, letTheAddressLand } = await openHeld(page, NEW_CONTRACT, SIGN_IN, {
        "POST /contracts": lost,
      });
      await walkToDelivery(page, world.harvest.name);
      if (lostSession) await continueTo(page, "Corretor e classificação (opcional)");
      const back = page.getByRole("button", { name: "Voltar", exact: true });
      await expect(back).toBeVisible();
      holdTheNextPage();
      await (lostSession ? page.getByRole("button", { name: "Cadastrar contrato" }).click() : signOut(page));
      await leaving;
      const there = await actIfThere(back, () => back.click());
      await letTheAddressLand();
      await expect(page).toHaveURL(lostSession ? /\/entrar\?retorno=.*etapa%3D6&motivo=sessao$/ : /\/entrar$/);
      expect(arrivals).toHaveLength(1);
      expect(there).toBe(false);
      if (lostSession) expect(await draftQuantities(page)).toEqual([sacks(500)]);
      else expect(await draftQuantities(page)).toEqual([]);
    });
  }
});

test.describe("The page always follows the company", () => {
  test("when the member changes the company while the page is still going to the address", async ({ page }) => {
    const { hold, letTheAddressLand } = await openHeld(page, LIST, "/", commissionPages(emptyPage));
    await goToThirdPage(page, hold);
    await page.locator("header").getByRole("button", { name: new RegExp(owner.name) }).click();
    await page.getByRole("button", { name: new RegExp(`^${farm.name}`) }).click();
    await letTheAddressLand();
    await expect(page).not.toHaveURL(new RegExp(LIST));
    await expect(page.locator("header").getByRole("button", { name: new RegExp(farm.name) })).toBeVisible();
  });

  test("and the save asked for just before is not sent to the other company, with a notice", async ({ page }) => {
    test.slow();
    let saves = 0;
    const { world, hold, letTheAddressLand } = await openHeld(page, NEW_CONTRACT, "/", {
      "POST /contracts": () => {
        saves += 1;
        return { status: 201, body: { data: worldOf(SHORT).purchaseFixed } };
      },
    });
    await goToLastStep(page, world.harvest.name, hold);
    await page.getByRole("button", { name: "Cadastrar contrato" }).click();
    await page.locator("header").getByRole("button", { name: new RegExp(owner.name) }).click();
    await page.getByRole("button", { name: new RegExp(`^${farm.name}`) }).click();
    await letTheAddressLand();
    await expect(page.getByText("Você mudou de companhia. O cadastro não foi salvo. Volte à companhia anterior e cadastre de novo.")).toBeVisible();
    await expect(page.locator("header").getByRole("button", { name: new RegExp(farm.name) })).toBeVisible();
    expect(saves).toBe(0);
    expect(await draftQuantities(page)).toEqual([]);
  });

  test("when the member changes to a company with fewer pages in the same list", async ({ page }) => {
    const { hold, letTheAddressLand } = await openHeld(page, `${LIST}?pagina=2`, "/", {
      "GET /companies": () => ({ status: 200, body: pageOf([owner, smaller]) }),
      "GET /company": (request) => ({
        status: 200,
        body: { data: request.headers()["x-company-id"] === smaller.id ? smaller : owner },
      }),
      "GET /commissions": (request) => ({
        status: 200,
        body:
          request.headers()["x-company-id"] === smaller.id
            ? { data: [], meta: { page: 2, per_page: 20, total: 4, totals: COMMISSION_TOTALS } }
            : { data: commissionRows(worldOf(SHORT)), meta: { page: 2, per_page: 20, total: 80, totals: COMMISSION_TOTALS } },
      }),
    });
    await expect(page.getByRole("button", { name: "Ir para a próxima página" })).toBeEnabled();
    await hold();
    await page.locator("header").getByRole("button", { name: new RegExp(owner.name) }).click();
    await page.getByRole("button", { name: new RegExp(`^${smaller.name}`) }).click();
    await letTheAddressLand();
    await expect(page).not.toHaveURL(new RegExp(LIST));
    await expect(page.locator("header").getByRole("button", { name: new RegExp(smaller.name) })).toBeVisible();
  });

  test("when the company is gone while the page is still going to the address", async ({ page }) => {
    let gone = false;
    const { hold, letTheAddressLand } = await openHeld(page, LIST, PICKER, {
      ...commissionPages(emptyPage),
      "GET /company": () =>
        gone
          ? { status: 404, body: errorBody("not_found", "Registro não encontrado.") }
          : { status: 200, body: { data: owner } },
    });
    await goToThirdPage(page, hold);
    gone = true;
    const answer = page.waitForResponse((response) => new URL(response.url()).pathname === "/company" && response.status() === 404);
    await checkTheCompanyLater(page);
    await answer;
    await letTheAddressLand();
    await expect(page).toHaveURL(/\/companhias\?retorno=%2Ffinanceiro%2Fcomissoes%3Fpagina%3D3$/);
  });

  for (const listed of [true, false]) {
    test(`from the notice of a removed company that ${listed ? "is still" : "is no longer"} in the list of companies`, async ({ page }) => {
      const removed = aCompany({
        id: owner.id,
        purge: {
          status: "scheduled",
          purge_at: "2099-01-10T12:00:00Z",
          requested_by: "u1",
          requested_by_name: "Luan Dias",
        },
      });
      let gone = false;
      const { hold, letTheAddressLand } = await openHeld(page, LIST, PICKER, {
        ...commissionPages(emptyPage),
        "GET /companies": () => ({ status: 200, body: pageOf(gone && !listed ? [farm] : [removed, farm]) }),
        "GET /company": () =>
          gone
            ? { status: 404, body: errorBody("not_found", "Registro não encontrado.") }
            : { status: 200, body: { data: removed } },
      });
      await goToThirdPage(page, hold);
      gone = true;
      await checkTheCompanyLater(page);
      await page.getByRole("alertdialog").getByRole("button", { name: "Escolher outra companhia" }).click();
      await letTheAddressLand();
      await expect(page).toHaveURL(/\/companhias(\?retorno=[^&]*)?$/);
      await expect(page.getByRole("alertdialog")).toHaveCount(0);
    });
  }
});

test.describe("The page always leaves the form after a save", () => {
  const saved = worldOf(SHORT).purchaseFixed;
  const RECORD = `/comercial/contratos/${saved.id}`;

  test("when the save is answered while the step is still going to the address", async ({ page }) => {
    test.slow();
    const { world, arrivals, hold, letTheAddressLand } = await openHeld(page, NEW_CONTRACT, RECORD, {
      "POST /contracts": () => ({ status: 201, body: { data: saved } }),
    });
    await goToLastStep(page, world.harvest.name, hold);
    await page.getByRole("button", { name: "Cadastrar contrato" }).click();
    await letTheAddressLand();
    await expect(page).toHaveURL(new RegExp(`${RECORD}$`));
    expect(arrivals).toHaveLength(1);
  });

  test("and a double click while the step is still going to the address sends one save", async ({ page }) => {
    test.slow();
    let saves = 0;
    const { world, hold, letTheAddressLand } = await openHeld(page, NEW_CONTRACT, RECORD, {
      "POST /contracts": () => {
        saves += 1;
        return { status: 201, body: { data: saved } };
      },
    });
    await goToLastStep(page, world.harvest.name, hold);
    await page.getByRole("button", { name: "Cadastrar contrato" }).dblclick();
    await expect(page.getByRole("button", { name: "Cadastrando…" })).toBeDisabled();
    expect(saves).toBe(0);
    await letTheAddressLand();
    await expect(page).toHaveURL(new RegExp(`${RECORD}$`));
    expect(saves).toBe(1);
  });

  for (const how of ["the session ended", "the member left by a link"] as const) {
    test(`and stays where the member is when it is answered after ${how}`, async ({ page }) => {
      test.slow();
      let ended = false;
      let answer = () => {};
      const answered = new Promise<void>((resolve) => (answer = resolve));
      const { world, arrivals } = await openHeld(page, NEW_CONTRACT, RECORD, {
        "GET /company": () => (ended ? lost() : { status: 200, body: { data: owner } }),
        "POST /contracts": async () => {
          await answered;
          return { status: 201, body: { data: saved } };
        },
      });
      await goToLastStep(page, world.harvest.name, async () => {});
      const sent = page.waitForRequest((request) => request.method() === "POST" && request.url().endsWith("/contracts"));
      await page.getByRole("button", { name: "Cadastrar contrato" }).click();
      await sent;
      if (how === "the session ended") {
        ended = true;
        await checkTheCompanyLater(page);
        await expect(page).toHaveURL(/\/entrar\?retorno=.*motivo=sessao$/);
      } else {
        await page.locator('main a[href="/comercial/contratos"]:visible').first().click();
        await expect(page).toHaveURL(/\/comercial\/contratos$/);
      }
      const there = page.url();
      answer();
      await expect(page.getByText(/^Contrato .*cadastrado\.$/)).toBeVisible();
      await page.waitForTimeout(500);
      expect(arrivals).toEqual([]);
      expect(page.url()).toBe(there);
    });
  }

  for (const how of ["saved after the member signed out", "refused after the member left by a link"] as const) {
    test(`and tells only the member who sent it when it is ${how}`, async ({ page }) => {
      test.slow();
      const refusal = "O contrato não pode ser cadastrado com estes dados.";
      const signsOut = how === "saved after the member signed out";
      let answer = () => {};
      const answered = new Promise<void>((resolve) => (answer = resolve));
      const { world } = await openHeld(page, NEW_CONTRACT, RECORD, {
        "DELETE /auth/sessions/current": () => ({ status: 204 }),
        "POST /contracts": async () => {
          await answered;
          return signsOut
            ? { status: 201, body: { data: saved } }
            : { status: 422, body: errorBody("invalid", refusal) };
        },
      });
      await goToLastStep(page, world.harvest.name, async () => {});
      const isRegister = (request: Request) => request.method() === "POST" && request.url().endsWith("/contracts");
      const sent = page.waitForRequest(isRegister);
      await page.getByRole("button", { name: "Cadastrar contrato" }).click();
      await sent;
      if (signsOut) {
        await signOut(page);
        await expect(page).toHaveURL(/\/entrar$/);
      } else {
        await page.locator('main a[href="/comercial/contratos"]:visible').first().click();
        await expect(page).toHaveURL(/\/comercial\/contratos$/);
      }
      const ended = page.waitForEvent("requestfinished", isRegister);
      answer();
      await ended;
      if (signsOut) {
        await page.waitForTimeout(500);
        expect(await page.getByText(/^Contrato .*cadastrado\.$/).count()).toBe(0);
        await expect(page).toHaveURL(/\/entrar$/);
        return;
      }
      await expect(page.getByText(refusal)).toBeVisible();
      await expect(page).toHaveURL(/\/comercial\/contratos$/);
    });
  }

  for (const how of ["at once", "after the member left by a link"] as const) {
    test(`and Back never finds it ready to be saved again: answered ${how}`, async ({ page }) => {
      test.slow();
      let saves = 0;
      let answer = () => {};
      const answered = new Promise<void>((resolve) => (answer = resolve));
      if (how === "at once") answer();
      const { world } = await openHeld(page, NEW_CONTRACT, RECORD, {
        "POST /contracts": async () => {
          saves += 1;
          await answered;
          return { status: 201, body: { data: saved } };
        },
      });
      await goToLastStep(page, world.harvest.name, async () => {});
      const register = page.getByRole("button", { name: "Cadastrar contrato" });
      await register.click();
      if (how === "at once") {
        await expect(page).toHaveURL(new RegExp(`${RECORD}$`));
      } else {
        await expect.poll(() => saves).toBe(1);
        await page.locator('main a[href="/comercial/contratos"]:visible').first().click();
        await expect(page).toHaveURL(/\/comercial\/contratos$/);
        answer();
        await expect(page.getByText(/^Contrato .*cadastrado\.$/)).toBeVisible();
      }

      await page.goBack();

      await expect(page).toHaveURL(/\/comercial\/contratos\/novo/);
      await expect(page.getByRole("button", { name: "Continuar", exact: true })).toBeVisible();
      await expect(register).toHaveCount(0);
      expect(saves).toBe(1);
    });
  }
});
