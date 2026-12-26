import { expect, test, type Page } from "@playwright/test";

import { aMember, aUser, pageOf } from "@/test/factories";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { tabTo } from "./support/keyboard";
import { mockApi, owner, signedIn, storeActiveCompany, type Handlers } from "./support/mock-api";

const user = aUser();

const change = {
  id: "cr1",
  request_id: "rq1",
  actor_kind: "user",
  actor_id: "u-ana",
  actor_name: "Ana Souza",
  action: "party.partner.update",
  entity: "partner",
  entity_id: "p1",
  before: { name: "João da Silva", phone: "+5514999991111", types: ["producer"] },
  after: { name: "João da Silva", phone: "+5514999992222", types: ["producer", "customer"] },
  occurred_at: "2026-10-14T17:30:07Z",
  anonymized_at: null,
};
const request = {
  id: "rr1",
  request_id: "rq1",
  actor_kind: "user",
  actor_id: "u-ana",
  actor_name: "Ana Souza",
  method: "PATCH",
  route: "/partners/{id}",
  status: 200,
  duration_ms: 42,
  occurred_at: "2026-10-14T17:31:02Z",
  anonymized_at: null,
};
const requestDetail = {
  ...request,
  params: { id: "p1" },
  ip: "177.12.0.1",
  user_agent: "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/130.0 Safari/537.36",
};

function handlers(queries: string[], extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ user }),
    "GET /change-records": (req) => {
      queries.push(new URL(req.url()).search);
      return { status: 200, body: pageOf([change], 20) };
    },
    "GET /change-records/*": () => ({ status: 200, body: { data: change } }),
    "GET /request-records": (req) => {
      queries.push(new URL(req.url()).search);
      return { status: 200, body: pageOf([request], 20) };
    },
    "GET /request-records/*": () => ({ status: 200, body: { data: requestDetail } }),
    "GET /members": () => ({ status: 200, body: pageOf([aMember({ user_id: "u-ana", name: "Ana Souza" })]) }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function open(page: Page, path: string, extra: Handlers = {}) {
  const queries: string[] = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(queries, extra));
  await page.goto(path);
  await waitForHydration(page);
  return queries;
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

async function startAtTitle(page: Page) {
  await expect(async () => {
    await page.evaluate(() => {
      const heading = document.querySelector<HTMLElement>("main h1");
      heading?.setAttribute("tabindex", "-1");
      heading?.focus();
    });
    await expect(page.getByRole("heading", { level: 1 })).toBeFocused({ timeout: 1_000 });
  }).toPass();
}

test.describe("Registro de alterações with the keyboard only", () => {
  test("goes from the filters to one change and reads what changed", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "the filters are in a sheet on a phone; see the phone test");
    const queries = await open(page, "/auditoria/alteracoes");

    await startAtTitle(page);
    await tabTo(page, page.getByRole("button", { name: "Período: Últimos 7 dias" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("radiogroup", { name: "Período" })).toBeVisible();
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/periodo=30d/);
    await expect(page.getByRole("button", { name: "Período: Últimos 30 dias" })).toBeFocused();

    await tabTo(page, page.getByRole("button", { name: /^Mais filtros/ }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("dialog", { name: "Mais filtros" })).toBeVisible();
    await tabTo(page, page.getByRole("combobox", { name: "Quem fez: Todos" }));
    await page.keyboard.press("Enter");
    const search = page.getByRole("combobox", { name: "Buscar quem fez" });
    await expect(search).toBeFocused();
    await expect(page.getByRole("option", { name: /Ana Souza/ })).toBeVisible();
    await page.keyboard.type("ana");
    await expect(page.getByRole("option", { name: "Todos" })).toHaveCount(0);
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/quem=u-ana/);
    await expect(page.getByRole("combobox", { name: "Quem fez: Ana Souza" })).toBeFocused();
    await expect.poll(() => queries.at(-1) ?? "").toContain("actor_id=u-ana");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog", { name: "Mais filtros" })).toHaveCount(0);

    await tabTo(page, page.getByRole("link", { name: "Alteração de parceiro" }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 1, name: "Alteração de parceiro" })).toBeVisible();
    await expect(page.getByRole("cell", { name: "(14) 99999-2222" })).toBeVisible();

    await startAtTitle(page);
    await tabTo(page, page.getByRole("checkbox", { name: "Mostrar o que não mudou" }));
    await page.keyboard.press("Space");
    await expect(page.getByRole("checkbox", { name: "Mostrar o que não mudou" })).toBeChecked();
    await expect(page.getByRole("rowheader", { name: "Nome" })).toBeVisible();
    await expect(page.getByText("3 campos mostrados")).toBeAttached();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("moves between the record's links and back with the keyboard", async ({ page }) => {
    await open(page, "/auditoria/alteracoes/cr1");

    await startAtTitle(page);
    await tabTo(page, page.getByRole("link", { name: "Ver as outras alterações desta mesma requisição" }));
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/auditoria\/alteracoes\?requisicao=rq1&periodo=personalizado&de=2026-10-07&ate=2026-10-21$/);
    await expect(page.getByText("Só esta requisição")).toBeVisible();
    if (!isPhone(page)) {
      await expect(page.getByRole("button", { name: "Período: 07/10/2026 a 21/10/2026" }).first()).toBeVisible();
    }
  });

  test("removes the chip with the keyboard and puts the focus on the next chip (phone) or the Mais filtros button", async ({ page }) => {
    const queries = await open(page, "/auditoria/alteracoes?entidade=partner&registro=p1");

    await startAtTitle(page);
    await tabTo(page, page.getByRole("button", { name: "Só este registro (remover filtro)" }));
    await page.keyboard.press("Enter");

    await expect(page.getByText("Só este registro")).toHaveCount(0);
    const target = isPhone(page)
      ? page.getByRole("button", { name: /^Registro: .* \(remover filtro\)$/ })
      : page.getByRole("button", { name: /^Mais filtros/ });
    await expect(target).toBeFocused();
    await expect.poll(() => queries.at(-1) ?? "").toContain("from=");
    expect(queries.at(-1)).not.toContain("entity_id");
  });

  test("opens the support data and copies an id with the keyboard", { tag: "@visual" }, async ({ page }) => {
    await page.context().grantPermissions(["clipboard-read", "clipboard-write"]);
    await open(page, "/auditoria/alteracoes/cr1");

    const trigger = page.getByRole("button", { name: "Dados completos (para o suporte)" });
    await startAtTitle(page);
    await tabTo(page, trigger);
    await page.keyboard.press("Enter");
    await expect(trigger).toHaveAttribute("aria-expanded", "true");

    const copy = page.getByRole("button", { name: "Copiar Requisição" });
    await tabTo(page, copy);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("button", { name: "Copiado Requisição" })).toBeVisible();
    expect(await page.evaluate(() => navigator.clipboard.readText())).toBe("rq1");

    const before = page.getByRole("region", { name: "Antes" });
    await tabTo(page, before);
    await expect(before).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await trigger.focus();
    await page.keyboard.press("Space");
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
  });

  test("shows a focus indicator on every tab stop of the list", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "the phone has its own tab order; see the phone test");
    await open(page, "/auditoria/alteracoes");
    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
    await page.getByRole("button", { name: "Período: Últimos 7 dias" }).focus();

    expect(await focusIndicatorProblems(page, 12)).toEqual([]);
  });

  test("opens the filters sheet on a phone with the keyboard and brings the focus back", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "the sheet exists only on a phone");
    await open(page, "/auditoria/alteracoes");

    const filters = page.getByRole("button", { name: "Filtros", exact: true });
    await startAtTitle(page);
    await tabTo(page, filters);
    await page.keyboard.press("Enter");
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Registro: Todos" })).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Ação: Todas" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.keyboard.press("Escape");
    await expect(sheet).toHaveCount(0);
    await expect(filters).toBeFocused();
  });
});

test.describe("Registro de requisições with the keyboard only", () => {
  test("types a route, applies it with Enter, and opens a request", async ({ page }) => {
    test.skip(isPhone(page), "the route field is in a sheet on a phone; see the phone test");
    const queries = await open(page, "/auditoria/requisicoes");

    const route = page.getByRole("textbox", { name: "Rota" });
    await startAtTitle(page);
    await tabTo(page, page.getByRole("button", { name: /^Mais filtros/ }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("dialog", { name: "Mais filtros" })).toBeVisible();
    await tabTo(page, route);
    await expect(route).toHaveAccessibleDescription("Use o caminho como aparece na lista.");
    await page.keyboard.type("/partners/{id}");
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/rota=/);
    await expect.poll(() => new URLSearchParams(queries.at(-1) ?? "").get("route")).toBe("/partners/{id}");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog", { name: "Mais filtros" })).toHaveCount(0);

    await tabTo(page, page.getByRole("link", { name: "Alteração", exact: true }));
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { level: 1, name: "Alteração de /partners/{id}" })).toBeVisible();
    await startAtTitle(page);
    await tabTo(page, page.getByRole("link", { name: "Ver as alterações feitas por esta requisição" }));
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/auditoria\/alteracoes\?requisicao=rq1&periodo=personalizado&de=2026-10-07&ate=2026-10-21$/);
  });

  test("chooses the type and the result from the keyboard", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "the filters are in a sheet on a phone; see the phone test");
    const queries = await open(page, "/auditoria/requisicoes");

    await startAtTitle(page);
    await tabTo(page, page.getByRole("combobox", { name: "Tipo: Todos" }));
    await page.keyboard.press("Enter");
    await page.getByRole("option", { name: "Alteração (PATCH)" }).press("Enter");
    await expect(page).toHaveURL(/metodo=PATCH/);
    await expect.poll(() => queries.at(-1) ?? "").toContain("method=PATCH");

    await tabTo(page, page.getByRole("combobox", { name: "Resultado: Todos" }));
    await page.keyboard.press("Enter");
    await page.keyboard.type("conflito");
    await expect(page.getByRole("option", { name: "Todos" })).toHaveCount(0);
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/resultado=409/);
    await expect.poll(() => queries.at(-1) ?? "").toContain("status=409");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("applies the filters of the phone sheet with Aplicar", async ({ page }) => {
    test.skip(!isPhone(page), "the sheet exists only on a phone");
    const queries = await open(page, "/auditoria/requisicoes");

    await page.getByRole("button", { name: "Filtros", exact: true }).click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet).toBeVisible();
    await sheet.getByRole("textbox", { name: "Rota" }).fill("/tickets");
    await sheet.getByRole("button", { name: "Aplicar" }).click();

    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Filtros (1)" })).toBeVisible();
    await expect.poll(() => new URLSearchParams(queries.at(-1) ?? "").get("route")).toBe("/tickets");
  });
});
