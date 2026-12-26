import { expect, test, type Locator } from "@playwright/test";

import { anEmployee, aSheet } from "@/features/staff/test/factories";

import { waitForHydration } from "./support/hydration";
import { API_URL, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test("sends one punch for a double tap after a connection failure", async ({ page }) => {
  const now = new Date().toISOString();
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /employees/me/time-sheets/*": () => ({
      status: 200,
      body: { data: aSheet({ days: [] }), meta: { server_time: now, last_punch_id: null } },
    }),
    "GET /employees/me": () => ({ status: 200, body: { data: anEmployee() } }),
  });
  const posts: string[] = [];
  await page.route(`${API_URL}/time-punches`, async (route) => {
    const request = route.request();
    if (request.method() !== "POST") return route.fallback();
    posts.push(request.method());
    if (posts.length === 1) return route.abort("internetdisconnected");
    return route.fulfill({
      status: 201,
      headers: {
        "access-control-allow-origin": request.headers().origin ?? "",
        "access-control-allow-credentials": "true",
        "content-type": "application/json",
      },
      body: JSON.stringify({ data: { id: "p9", punched_at: now, role: "entrada" } }),
    });
  });
  await page.goto("/inicio");
  await waitForHydration(page);

  const button = page.getByRole("button", { name: "Registrar ponto" });
  await button.click();
  await expect(page.getByRole("alert").filter({ hasText: "Não deu para confirmar o ponto." })).toBeVisible();

  await button.dblclick();
  await expect(page.getByText(/^Ponto registrado às \d{2}:\d{2}\.$/)).toBeVisible();
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  expect(posts).toHaveLength(2);
});

test("saves one punch when the answer is lost, the page reloads, and the tap is made again", async ({ page }) => {
  const now = new Date().toISOString();
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /employees/me/time-sheets/*": () => ({
      status: 200,
      body: { data: aSheet({ days: [] }), meta: { server_time: now, last_punch_id: null } },
    }),
    "GET /employees/me": () => ({ status: 200, body: { data: anEmployee() } }),
  });
  const keys: string[] = [];
  const saved = new Set<string>();
  await page.route(`${API_URL}/time-punches`, async (route) => {
    const request = route.request();
    if (request.method() !== "POST") return route.fallback();
    const key = request.headers()["idempotency-key"];
    const repeated = saved.has(key);
    keys.push(key);
    saved.add(key);
    if (keys.length === 1) return route.abort("connectionreset");
    return route.fulfill({
      status: repeated ? 200 : 201,
      headers: {
        "access-control-allow-origin": request.headers().origin ?? "",
        "access-control-allow-credentials": "true",
        "content-type": "application/json",
      },
      body: JSON.stringify({ data: { id: "p9", punched_at: now, role: "entrada" } }),
    });
  });
  await page.goto("/inicio");
  await waitForHydration(page);
  await page.getByRole("button", { name: "Registrar ponto" }).click();
  await expect(page.getByRole("alert").filter({ hasText: "Não deu para confirmar o ponto." })).toBeVisible();

  await page.reload();
  await waitForHydration(page);
  await page.getByRole("button", { name: "Registrar ponto" }).click();
  await expect(page.getByText(/^Ponto registrado às \d{2}:\d{2}\.$/)).toBeVisible();
  expect(keys).toHaveLength(2);
  expect(keys[0]).toBeTruthy();
  expect(saved.size).toBe(1);
});

test("gives up a punch with no answer after 15 seconds", async ({ page }) => {
  const now = new Date().toISOString();
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /employees/me/time-sheets/*": () => ({
      status: 200,
      body: { data: aSheet({ days: [] }), meta: { server_time: now, last_punch_id: null } },
    }),
    "GET /employees/me": () => ({ status: 200, body: { data: anEmployee() } }),
  });
  const sent: unknown[] = [];
  await page.route(`${API_URL}/time-punches`, async (route) => {
    if (route.request().method() !== "POST") return route.fallback();
    sent.push(route.request().postDataJSON());
  });
  await page.goto("/inicio");
  await waitForHydration(page);
  await expect(page.getByText("Você ainda não registrou o ponto hoje.")).toBeAttached();
  await page.getByRole("button", { name: "Registrar ponto" }).click();

  await expect(page.getByRole("button", { name: "Registrando…" })).toBeDisabled();
  await expect(page.getByRole("alert").filter({ hasText: "Não deu para confirmar o ponto." })).toBeVisible({ timeout: 20_000 });
  await expect(page.getByRole("button", { name: "Registrar ponto" })).toBeEnabled();
  expect(sent).toEqual([{ last_punch_id: null }]);
});

test.describe("on a short phone", () => {
  test.use({ viewport: { width: 360, height: 560 } });

  test("shows the result of each tap above the fixed bar", async ({ page }) => {
    const now = new Date().toISOString();
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /employees/me/time-sheets/*": () => ({
        status: 200,
        body: { data: aSheet({ days: [] }), meta: { server_time: now, last_punch_id: null } },
      }),
      "GET /employees/me": () => ({ status: 200, body: { data: anEmployee() } }),
    });
    let posts = 0;
    await page.route(`${API_URL}/time-punches`, async (route) => {
      const request = route.request();
      if (request.method() !== "POST") return route.fallback();
      posts += 1;
      if (posts === 1) return route.abort("internetdisconnected");
      return route.fulfill({
        status: 201,
        headers: {
          "access-control-allow-origin": request.headers().origin ?? "",
          "access-control-allow-credentials": "true",
          "content-type": "application/json",
        },
        body: JSON.stringify({ data: { id: "p9", punched_at: now, role: "entrada" } }),
      });
    });
    await page.goto("/inicio");
    await waitForHydration(page);
    await expect(page.getByText("Você ainda não registrou o ponto hoje.")).toBeAttached();

    const button = page.getByRole("button", { name: "Registrar ponto" });
    const seenAboveTheBar = async (result: Locator) => {
      await expect(result).toBeVisible();
      await expect
        .poll(async () => {
          const alert = await result.boundingBox();
          const bar = await button.boundingBox();
          return alert !== null && bar !== null && alert.y >= 56 && alert.y + alert.height <= bar.y - 16;
        })
        .toBe(true);
    };

    await button.click();
    await seenAboveTheBar(page.getByRole("alert").filter({ hasText: "Não deu para confirmar o ponto." }));
    await button.click();
    await seenAboveTheBar(page.getByRole("status").filter({ hasText: /Ponto registrado às \d{2}:\d{2}\./ }));
  });
});
