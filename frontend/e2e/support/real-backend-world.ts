import { expect, test, type APIRequestContext, type Browser, type Page } from "@playwright/test";

import { wcagViolations } from "./axe";
import { randomCpf, randomMobile } from "./documents";
import { API_URL } from "./mock-api";
import { logInViaApi, newPerson, registerViaApi, type Person } from "./real-backend";

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";

export type World = { request: APIRequestContext; companyId: string; userId: string };

type Method = "get" | "post" | "patch" | "put";

export async function api<T>(
  world: World,
  method: Method,
  path: string,
  data?: unknown,
  expected = method === "post" ? 201 : 200,
): Promise<T> {
  const response = await world.request[method](`${API_URL}${path}`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
    data,
  });
  const text = await response.text();
  expect(response.status(), `${method} ${path}: ${text}`).toBe(expected);
  return (text ? (JSON.parse(text) as { data: T }).data : undefined) as T;
}

async function chooseCompany(page: Page, companyId: string): Promise<void> {
  await page.addInitScript((id) => {
    window.localStorage.setItem("active_company_id", id);
    window.sessionStorage.setItem("active_company_id", id);
  }, companyId);
}

export async function newWorld(page: Page, label: string): Promise<World> {
  const request = page.context().request;
  const owner = await registerViaApi(request, newPerson(label));
  await logInViaApi(request, owner, owner.email, "sign_up");
  let companyId = "";
  await expect
    .poll(
      async () => {
        const created = await request.post(`${API_URL}/companies`, {
          headers: { Origin: ORIGIN },
          data: { name: "Cerealista E2E Publicação", document: randomCpf(), kind: "grain_merchant" },
        });
        if (created.status() === 201) companyId = ((await created.json()) as { data: { id: string } }).data.id;
        return created.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  await chooseCompany(page, companyId);
  return { request, companyId, userId: owner.id };
}

export async function newMember(
  browser: Browser,
  world: World,
  permissions: string[],
): Promise<{ page: Page; memberId: string; person: Person }> {
  const context = await browser.newContext();
  const person = await registerViaApi(context.request, { ...newPerson("membro"), name: "Membro E2E" });
  await logInViaApi(context.request, person, person.email, "sign_up");
  let memberId = "";
  await expect
    .poll(
      async () => {
        const added = await world.request.post(`${API_URL}/members`, {
          headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
          data: { contact: person.email, role: "restricted", permissions },
        });
        if (added.status() === 201) memberId = ((await added.json()) as { data: { id: string } }).data.id;
        return added.status();
      },
      { timeout: 20_000, intervals: [500, 1_000, 2_000] },
    )
    .toBe(201);
  const page = await context.newPage();
  await chooseCompany(page, world.companyId);
  return { page, memberId, person };
}

export function newPartner(world: World, name: string, type: string): Promise<{ id: string }> {
  return api(world, "post", "/partners", {
    name,
    document: randomCpf(),
    phone: `+55${randomMobile()}`,
    types: [type],
  });
}

export function dayInBrasilia(offsetDays = 0): string {
  const moment = new Date(Date.now() + offsetDays * 86_400_000);
  return moment.toLocaleDateString("sv-SE", { timeZone: "America/Sao_Paulo" });
}

export function monthsAgo(months: number): string {
  const [year, month] = dayInBrasilia().split("-").map(Number);
  return new Date(Date.UTC(year, month - 1 - months, 1)).toISOString().slice(0, 7);
}

export async function grain(world: World) {
  const product = await api<{ id: string }>(world, "post", "/products", {
    name: "Soja E2E",
    category: "grain",
    subcategory: "soybean",
    unit: "kilogram",
  });
  const harvest = await api<{ id: string }>(world, "post", "/harvests", {
    name: "Safra E2E",
    crop: "soybean",
    starts_on: dayInBrasilia(-200),
    ends_on: dayInBrasilia(100),
  });
  return { productId: product.id, harvestId: harvest.id };
}

export const sacks = (count: number) => count * 60_000;

export async function picture(page: Page, name: string): Promise<void> {
  const path = `e2e-pictures/${name}.png`;
  await page.screenshot({ path, fullPage: true, animations: "disabled" });
  await test.info().attach(name, { path, contentType: "image/png" });
}

export async function checkAccessible(page: Page): Promise<void> {
  expect.soft(await wcagViolations(page), `axe at ${page.url()}`).toEqual([]);
}
