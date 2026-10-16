import { expect, test, type Page } from "@playwright/test";

import { aMember, aUser, pageOf } from "@/test/factories";

import { waitForHydration } from "./support/hydration";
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
  before: { name: "João da Silva" },
  after: { name: "João da Silva", phone: "+5514999992222" },
  occurred_at: "2026-10-14T17:30:07Z",
  anonymized_at: null,
};
const request = {
  id: "rr1",
  request_id: "rq1",
  actor_kind: "user",
  actor_id: "u-ana",
  actor_name: "Ana Souza",
  method: "DELETE",
  route: "/partners/{id}",
  status: 403,
  duration_ms: 8,
  occurred_at: "2026-10-14T17:31:02Z",
  anonymized_at: null,
};

type Sent = Record<string, string>;

function lastSent(queries: string[]): Sent {
  return Object.fromEntries(new URLSearchParams(queries.at(-1) ?? ""));
}

function handlers(queries: string[], extra: Handlers = {}): Handlers {
  return {
    ...signedIn({ user }),
    "GET /change-records": (req) => {
      queries.push(new URL(req.url()).search);
      return { status: 200, body: pageOf([change], 20) };
    },
    "GET /request-records": (req) => {
      queries.push(new URL(req.url()).search);
      return { status: 200, body: pageOf([request], 20) };
    },
    "GET /members": () => ({ status: 200, body: pageOf([aMember({ user_id: "u-ana", name: "Ana Souza" })]) }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf([]) }),
    ...extra,
  };
}

async function open(page: Page, path: string, now = "2026-10-15T15:00:00Z") {
  const queries: string[] = [];
  await page.clock.install({ time: new Date(now) });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(queries));
  await page.goto(path);
  await waitForHydration(page);
  return queries;
}

test.describe("Registro de alterações: period and filters on the wire", () => {
  test("asks for the last 7 days by default, with the Brasília offset on both ends", async ({ page }) => {
    const queries = await open(page, "/auditoria/alteracoes");

    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
    expect(lastSent(queries)).toMatchObject({
      from: "2026-10-09T00:00:00.000-03:00",
      to: "2026-10-15T23:59:59.999-03:00",
      page: "1",
      per_page: "20",
    });
  });

  test("still asks for the 15th at 23:30 in Brasília, already the 16th in UTC", async ({ page }) => {
    const queries = await open(page, "/auditoria/alteracoes?periodo=hoje", "2026-10-16T02:30:00Z");

    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
    expect(lastSent(queries)).toMatchObject({
      from: "2026-10-15T00:00:00.000-03:00",
      to: "2026-10-15T23:59:59.999-03:00",
    });
  });

  test("sends the filters of the URL with the API's names", async ({ page }) => {
    const queries = await open(
      page,
      "/auditoria/alteracoes?quem=u-ana&entidade=partner&acao=party.partner.update&registro=p1&requisicao=rq1&periodo=30d&pagina=2&por_pagina=50",
    );

    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
    expect(lastSent(queries)).toMatchObject({
      actor_id: "u-ana",
      entity: "partner",
      action: "party.partner.update",
      entity_id: "p1",
      request_id: "rq1",
      from: "2026-09-16T00:00:00.000-03:00",
      to: "2026-10-15T23:59:59.999-03:00",
      page: "2",
      per_page: "50",
    });
  });

  test("sends no period when opened from a record", async ({ page }) => {
    const queries = await open(page, "/auditoria/alteracoes?entidade=partner&registro=p1");

    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
    const sent = lastSent(queries);
    expect(sent).toMatchObject({ entity: "partner", entity_id: "p1" });
    expect(sent).not.toHaveProperty("from");
    expect(sent).not.toHaveProperty("to");
  });

  test("sends no period when opened from a request", async ({ page }) => {
    const queries = await open(page, "/auditoria/alteracoes?requisicao=rq1");

    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
    const sent = lastSent(queries);
    expect(sent).toMatchObject({ request_id: "rq1" });
    expect(sent).not.toHaveProperty("from");
    expect(sent).not.toHaveProperty("to");
  });

  test("sends a custom period with the offset of those days", async ({ page }) => {
    const queries = await open(page, "/auditoria/alteracoes?periodo=personalizado&de=2026-10-01&ate=2026-10-05");

    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
    expect(lastSent(queries)).toMatchObject({
      from: "2026-10-01T00:00:00.000-03:00",
      to: "2026-10-05T23:59:59.999-03:00",
    });
  });

  test("falls back to the last 7 days when the custom period ends before it starts", async ({ page }) => {
    const queries = await open(page, "/auditoria/alteracoes?periodo=personalizado&de=2026-10-10&ate=2026-10-01");

    await expect(page.getByRole("link", { name: "Alteração de parceiro" })).toBeVisible();
    expect(lastSent(queries)).toMatchObject({
      from: "2026-10-09T00:00:00.000-03:00",
      to: "2026-10-15T23:59:59.999-03:00",
    });
  });

  test("shows the time of the record in Brasília, with seconds", async ({ page }) => {
    await open(page, "/auditoria/alteracoes");

    await expect(page.getByText("14/10/2026 14:30:07").first()).toBeVisible();
  });
});

test.describe("Registro de requisições: period and filters on the wire", () => {
  test("asks for today by default, with the Brasília offset on both ends", async ({ page }) => {
    const queries = await open(page, "/auditoria/requisicoes");

    await expect(page.getByRole("link", { name: "Remoção" })).toBeVisible();
    expect(lastSent(queries)).toMatchObject({
      from: "2026-10-15T00:00:00.000-03:00",
      to: "2026-10-15T23:59:59.999-03:00",
      page: "1",
      per_page: "20",
    });
  });

  test("still asks for the 15th at 23:30 in Brasília, already the 16th in UTC", async ({ page }) => {
    const queries = await open(page, "/auditoria/requisicoes", "2026-10-16T02:30:00Z");

    await expect(page.getByRole("link", { name: "Remoção" })).toBeVisible();
    expect(lastSent(queries)).toMatchObject({
      from: "2026-10-15T00:00:00.000-03:00",
      to: "2026-10-15T23:59:59.999-03:00",
    });
  });

  test("sends the filters of the URL with the API's names", async ({ page }) => {
    const queries = await open(
      page,
      "/auditoria/requisicoes?quem=u-ana&metodo=delete&resultado=403&rota=%2Fpartners%2F%7Bid%7D&periodo=7d",
    );

    await expect(page.getByRole("link", { name: "Remoção" })).toBeVisible();
    expect(lastSent(queries)).toMatchObject({
      actor_id: "u-ana",
      method: "DELETE",
      status: "403",
      route: "/partners/{id}",
      from: "2026-10-09T00:00:00.000-03:00",
      to: "2026-10-15T23:59:59.999-03:00",
    });
  });

  test("leaves out a result code outside 100 to 599", async ({ page }) => {
    const queries = await open(page, "/auditoria/requisicoes?resultado=600");

    await expect(page.getByRole("link", { name: "Remoção" })).toBeVisible();
    expect(lastSent(queries)).not.toHaveProperty("status");
  });

  test("shows the time of the record in Brasília, with seconds", async ({ page }) => {
    await open(page, "/auditoria/requisicoes");

    await expect(page.getByText("14/10/2026 14:31:02").first()).toBeVisible();
  });
});
