import { expect, test, type Page } from "@playwright/test";

import { aMember, aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const user = aUser();

const LONG_ROUTE = `/${"segmento-muito-comprido-sem-quebra/".repeat(4)}{id}`;
const LONG_ACTION = "weighing.some_extremely_long_action_name_that_is_not_in_the_registry_at_all";
const LONG_NAME = "Cooperativa Agropecuária dos Produtores Rurais do Vale do Alto Paranapanema Ltda";

const partnerUpdate = {
  id: "cr1",
  request_id: "rq1",
  actor_kind: "user",
  actor_id: "u-ana",
  actor_name: LONG_NAME,
  action: "party.partner.update",
  entity: "partner",
  entity_id: "p1",
  before: { name: LONG_NAME, phone: "+5514999991111", address: { street: "Rua A" } },
  after: { name: LONG_NAME, phone: "+5514999992222", address: { street: `Avenida ${"Comprida ".repeat(12)}` } },
  occurred_at: "2026-10-14T17:30:07Z",
  anonymized_at: null,
};
const unknownAction = {
  ...partnerUpdate,
  id: "cr2",
  action: LONG_ACTION,
  entity: "entidade_desconhecida_com_nome_muito_comprido_para_caber",
  before: null,
  after: { chave_desconhecida_muito_comprida_sem_espacos_para_forcar_quebra: "x".repeat(120) },
};
const anonymized = {
  ...partnerUpdate,
  id: "cr3",
  action: "party.partner.purge",
  actor_name: null,
  before: { name: "[anonymized]", phone: "[anonymized]" },
  after: null,
  anonymized_at: "2026-10-15T12:00:05Z",
};

const requests = [
  { status: 200, method: "GET", route: LONG_ROUTE },
  { status: 302, method: "PUT", route: "/x" },
  { status: 403, method: "DELETE", route: "/partners/{id}" },
  { status: 500, method: "POST", route: "/tickets" },
].map((item, index) => ({
  id: `rr${index + 1}`,
  request_id: `rq${index + 1}`,
  actor_kind: "user",
  actor_id: "u-ana",
  actor_name: LONG_NAME,
  duration_ms: 42 + index,
  occurred_at: "2026-10-14T17:31:02Z",
  anonymized_at: null,
  ...item,
}));

function handlers(extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ user }),
    "GET /change-records": () => ({ status: 200, body: pageOf([partnerUpdate, unknownAction, anonymized], 20) }),
    "GET /change-records/*": (_request, [id]) => ({
      status: 200,
      body: { data: [partnerUpdate, unknownAction, anonymized].find((item) => item.id === id) ?? partnerUpdate },
    }),
    "GET /request-records": () => ({ status: 200, body: pageOf(requests, 20) }),
    "GET /request-records/*": (_request, [id]) => ({
      status: 200,
      body: {
        data: {
          ...(requests.find((item) => item.id === id) ?? requests[0]),
          params: { page: 2, per_page: 20, search: "[anonymized]", [`chave_${"longa_".repeat(12)}`]: "y".repeat(100) },
          ip: "177.12.0.1",
          user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0 Safari/537.36",
        },
      },
    }),
    "GET /members": () => ({ status: 200, body: pageOf([aMember({ user_id: "u-ana", name: LONG_NAME })]) }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(extra));
  await page.goto(path);
  await waitForHydration(page);
}

const width = (page: Page) => page.viewportSize()?.width ?? 1280;
const isPhone = (page: Page) => width(page) < 768;
const isTablet = (page: Page) => width(page) >= 768 && width(page) < 1024;

async function expectFits(page: Page) {
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
}

test.describe("Registro de alterações at every width", () => {
  test("keeps long names, unknown codes, and anonymized records inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/auditoria/alteracoes");

    await expect(page.getByRole("link", { name: LONG_ACTION })).toBeVisible();
    await expectFits(page);
  });

  test("uses list items on a phone and a table from 768 px", async ({ page }) => {
    await open(page, "/auditoria/alteracoes");

    if (isPhone(page)) {
      await expect(page.getByRole("list", { name: "Registros de alterações" })).toBeVisible();
      await expect(page.getByRole("table")).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Período: Últimos 7 dias" })).toHaveCount(0);
      await expect(page.getByRole("combobox", { name: "Quem fez: Todos" })).toHaveCount(0);
      await expect(page.getByRole("combobox", { name: "Registro: Todos" })).toHaveCount(0);
      await expect(page.getByRole("combobox", { name: "Ação: Todas" })).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Filtros", exact: true })).toBeVisible();
    } else {
      await expect(page.getByRole("table", { name: "Registros de alterações" })).toBeVisible();
      await expect(page.getByRole("combobox", { name: "Registro: Todos" })).toBeVisible();
      await expect(page.getByRole("combobox", { name: "Ação: Todas" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Filtros", exact: true })).toHaveCount(0);
    }
  });

  test("shows four columns from 1024 px and folds Registro under the action between 768 and 1023 px", async ({
    page,
  }) => {
    test.skip(isPhone(page), "a phone shows list items");
    await open(page, "/auditoria/alteracoes");

    const headers = page.getByRole("columnheader");
    if (isTablet(page)) {
      await expect(headers).toHaveText(["O que foi feito", "Quem fez", "Quando"]);
      await expect(page.getByRole("row").nth(1)).toContainText("Parceiro");
    } else {
      await expect(headers).toHaveText(["O que foi feito", "Quem fez", "Registro", "Quando"]);
    }
  });

  test("opens the filters sheet on a phone without a violation, and keeps the period inline", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "the sheet exists only on a phone");
    await open(page, "/auditoria/alteracoes");

    await page.getByRole("button", { name: "Filtros", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet).toBeVisible();
    await expect(sheet.getByRole("button", { name: "Período: Últimos 7 dias" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Registro: Todos" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Ação: Todas" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Quem fez: Todos" })).toBeVisible();
    await expect(sheet.getByRole("button", { name: "Aplicar" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("opens the period as a bottom sheet on a phone and as a popover from 768 px, with no violation", { tag: "@visual" }, async ({
    page,
  }) => {
    await open(page, "/auditoria/alteracoes");

    if (isPhone(page)) await page.getByRole("button", { name: "Filtros", exact: true }).click();
    await page.getByRole("button", { name: "Período: Últimos 7 dias" }).click();
    await expect(page.getByRole("radiogroup", { name: "Período" })).toBeVisible();
    if (isPhone(page)) await expect(page.getByRole("dialog").last()).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the touch targets of the record's chip at 44 px on a phone", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "the 44 px targets are for a phone");
    await open(page, "/auditoria/alteracoes?entidade=partner&registro=p1");

    const remove = await page.getByRole("button", { name: "Só este registro (remover filtro)" }).boundingBox();
    expect(remove?.width).toBeGreaterThanOrEqual(43.99);
    expect(remove?.height).toBeGreaterThanOrEqual(43.99);
    await expectFits(page);
  });
});

test.describe("Uma alteração at every width", () => {
  test("keeps long values inside the screen, with the diff as blocks on a phone", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/auditoria/alteracoes/cr1");

    await expect(page.getByRole("heading", { level: 1, name: "Alteração de parceiro" })).toBeVisible();
    if (isPhone(page)) {
      await expect(page.getByRole("list", { name: "O que mudou" })).toBeVisible();
      await expect(page.getByRole("heading", { level: 3, name: "Telefone" })).toBeVisible();
      await expect(page.getByRole("table")).toHaveCount(0);
    } else {
      await expect(page.getByRole("table", { name: "O que mudou" })).toBeVisible();
      await expect(page.getByRole("columnheader")).toHaveText(["Campo", "Antes", "Depois"]);
    }
    await expectFits(page);
  });

  test("keeps the raw data of an unknown record inside the screen with every field shown", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/auditoria/alteracoes/cr2");

    await expect(page.getByRole("heading", { level: 1, name: LONG_ACTION })).toBeVisible();
    await page.getByRole("button", { name: "Dados completos (para o suporte)" }).click();
    await expect(page.getByRole("region", { name: "Depois" })).toBeVisible();
    await expectFits(page);
  });

  test("shows the anonymized values as text without a violation", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/auditoria/alteracoes/cr3");

    await expect(page.getByRole("heading", { level: 2, name: "Dados apagados" })).toBeVisible();
    await expect(page.getByText("Dado anonimizado").first()).toBeVisible();
    await expect(page.getByText("A pessoa a quem esses dados pertencem foi apagada do sistema.")).toBeVisible();
    await expectFits(page);
  });

  test("keeps the support buttons at 44 px on a phone", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "the 44 px targets are for a phone");
    await open(page, "/auditoria/alteracoes/cr1");

    await page.getByRole("button", { name: "Dados completos (para o suporte)" }).click();
    const copy = await page.getByRole("button", { name: "Copiar Requisição" }).boundingBox();
    expect(copy?.height).toBeGreaterThanOrEqual(43.99);
    const link = await page.getByRole("link", { name: "Ver o histórico deste registro" }).boundingBox();
    expect(link?.height).toBeGreaterThanOrEqual(43.99);
    await expectFits(page);
  });
});

test.describe("Registro de requisições at every width", () => {
  test("keeps a long route and every kind of result inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/auditoria/requisicoes");

    await expect(page.getByText("Concluída 200").first()).toBeVisible();
    await expect(page.getByText("Código 302").first()).toBeVisible();
    await expect(page.getByText("Recusada 403").first()).toBeVisible();
    await expect(page.getByText("Com erro 500").first()).toBeVisible();
    await expectFits(page);
  });

  test("uses list items on a phone and a table from 768 px", async ({ page }) => {
    await open(page, "/auditoria/requisicoes");

    if (isPhone(page)) {
      await expect(page.getByRole("list", { name: "Registros de requisições" })).toBeVisible();
      await expect(page.getByRole("table")).toHaveCount(0);
      await expect(page.getByRole("button", { name: "Filtros", exact: true })).toBeVisible();
      await expect(page.getByRole("textbox", { name: "Rota" })).toHaveCount(0);
    } else {
      await expect(page.getByRole("table", { name: "Registros de requisições" })).toBeVisible();
      await expect(page.getByRole("textbox", { name: "Rota" })).toHaveCount(0);
      await expect(page.getByRole("button", { name: /^Mais filtros/ })).toBeVisible();
    }
  });

  test("shows five columns from 1024 px and hides Duração between 768 and 1023 px", async ({ page }) => {
    test.skip(isPhone(page), "a phone shows list items");
    await open(page, "/auditoria/requisicoes");

    const headers = page.getByRole("columnheader");
    if (isTablet(page)) {
      await expect(headers).toHaveText(["O que foi pedido", "Quem fez", "Resultado", "Quando"]);
    } else {
      await expect(headers).toHaveText(["O que foi pedido", "Quem fez", "Resultado", "Duração", "Quando"]);
    }
  });

  test("opens the filters sheet on a phone with the route field, without a violation", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "the sheet exists only on a phone");
    await open(page, "/auditoria/requisicoes");

    await page.getByRole("button", { name: "Filtros", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet.getByRole("textbox", { name: "Rota" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Tipo: Todos" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Resultado: Todos" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("Uma requisição at every width", () => {
  test("keeps a long route and long parameters inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/auditoria/requisicoes/rr1");

    await expect(page.getByRole("heading", { level: 1 })).toContainText("Consulta de /segmento-muito-comprido");
    await expect(page.getByText("Busca: não guardado")).toBeVisible();
    await expect(page.getByText("Chrome em Windows")).toBeVisible();
    await expectFits(page);
  });

  for (const [id, label] of [
    ["rr2", "Código 302"],
    ["rr3", "Recusada 403"],
    ["rr4", "Com erro 500"],
  ] as const) {
    test(`shows "${label}" with its word, number, and icon, without a violation`, { tag: "@visual" }, async ({ page }) => {
      await open(page, `/auditoria/requisicoes/${id}`);

      const badge = page.locator("[data-slot='badge']").filter({ hasText: label }).first();
      await expect(badge).toBeVisible();
      await expect(badge.locator("svg")).toHaveAttribute("aria-hidden", "true");
      await expectFits(page);
    });
  }
});
