import { expect, test, type Page } from "@playwright/test";

import { aMember, aUser, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const user = aUser();

const partnerUpdate = {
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
const productRegister = {
  ...partnerUpdate,
  id: "cr2",
  actor_id: user.id,
  actor_name: user.name,
  action: "inventory.product.register",
  entity: "product",
  entity_id: "d1",
  before: null,
  after: { name: "Diesel S10" },
  occurred_at: "2026-10-14T12:02:41Z",
};
const movementBySystem = {
  ...partnerUpdate,
  id: "cr3",
  request_id: null,
  actor_kind: "system",
  actor_id: null,
  actor_name: null,
  action: "inventory.movement.register",
  entity: "movement",
  entity_id: "m1",
  before: null,
  after: { quantity: 12_000_000 },
};

function audit(extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ user }),
    "GET /change-records": () => ({
      status: 200,
      body: pageOf([partnerUpdate, productRegister, movementBySystem], 20),
    }),
    "GET /change-records/*": (_request, [id]) =>
      id === "cr1"
        ? { status: 200, body: { data: partnerUpdate } }
        : { status: 404, body: errorBody("not_found", "Registro não encontrado.") },
    "GET /members": () => ({ status: 200, body: pageOf([aMember({ user_id: "u-ana", name: "Ana Souza" })]) }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function openAs(page: Page, path: string, handlers: Handlers = audit()) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, handlers);
  await page.goto(path);
  await waitForHydration(page);
  return calls;
}

async function expectAccessible(page: Page) {
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Registro de alterações", () => {
  test("lists the changes in words, accessible at every width", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/auditoria/alteracoes");

    await expect(page).toHaveTitle("Registro de alterações · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1, name: "Registro de alterações" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
    await expect(page.getByText("14/10/2026 14:30:07").first()).toBeVisible();
    await expect(page.getByRole("main").getByText("Sistema", { exact: true }).first()).toBeVisible();
    await expect(page.getByText("Você").first()).toBeVisible();
    await expectAccessible(page);
  });

  test("filters by who did it, with the filter in the URL", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/auditoria/alteracoes");

    const phone = (page.viewportSize()?.width ?? 1280) < 768;
    await page.getByRole("button", { name: phone ? "Filtros" : /^Mais filtros/, exact: phone }).click();
    const panel = page.getByRole("dialog", { name: phone ? "Filtros" : "Mais filtros" });
    await panel.getByRole("combobox", { name: "Quem fez: Todos" }).click();
    await page.getByRole("option", { name: /Ana Souza/ }).click();
    if (phone) await panel.getByRole("button", { name: "Aplicar" }).click();

    await expect(page).toHaveURL(/quem=u-ana/);
    await expect(page.getByRole("button", { name: "Quem fez: Ana Souza (remover filtro)" })).toBeVisible();
    await expectAccessible(page);
  });

  test("opens a record's history with no period and a removable chip", { tag: "@visual" }, async ({ page }) => {
    const calls: string[] = [];
    await openAs(
      page,
      "/auditoria/alteracoes?entidade=partner&registro=p1",
      audit({
        "GET /change-records": (request) => {
          calls.push(new URL(request.url()).search);
          return { status: 200, body: pageOf([partnerUpdate], 20) };
        },
      }),
    );

    await expect(page.getByText("Só este registro")).toBeVisible();
    if ((page.viewportSize()?.width ?? 1280) >= 768) {
      await expect(page.getByRole("button", { name: "Período: Todo o período" }).first()).toBeVisible();
    }
    await expect.poll(() => calls.at(-1) ?? "").toContain("entity_id=p1");
    expect(calls.at(-1)).not.toContain("from=");
    await expectAccessible(page);
  });

  test("shows the empty state", { tag: "@visual" }, async ({ page }) => {
    await openAs(
      page,
      "/auditoria/alteracoes",
      audit({ "GET /change-records": () => ({ status: 200, body: pageOf([], 20) }) }),
    );

    await expect(page.getByRole("heading", { name: "Nenhuma alteração neste período" })).toBeVisible();
    await expectAccessible(page);
  });

  test("opens a change and shows what changed", { tag: "@visual" }, async ({ page }) => {
    test.slow();
    await openAs(page, "/auditoria/alteracoes");

    await page.getByRole("link", { name: "Alteração de parceiro" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Alteração de parceiro" })).toBeVisible();
    await expect(page).toHaveTitle("Alteração de parceiro · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 2, name: "O que mudou" })).toBeVisible();
    await expect(page.getByText("(14) 99999-2222")).toBeVisible();
    await expectAccessible(page);

    await page.getByRole("checkbox", { name: "Mostrar o que não mudou" }).click();
    await expect(page.getByText("3 campos mostrados")).toBeAttached();
    await page.getByRole("button", { name: "Dados completos (para o suporte)" }).click();
    await expect(page.getByRole("button", { name: "Copiar Alteração" })).toBeVisible();
    await expectAccessible(page);
  });

  test("shows the not-found state for a change of another company", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/auditoria/alteracoes/x");

    await expect(page.getByRole("heading", { name: "Registro não encontrado" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Voltar para o registro de alterações" })).toBeVisible();
    await expectAccessible(page);
  });
});
