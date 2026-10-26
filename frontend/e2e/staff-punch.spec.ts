import { expect, test } from "@playwright/test";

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
      body: { data: aSheet({ days: [] }), meta: { server_time: now } },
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
  await expect(page.getByRole("alert").filter({ hasText: "O ponto não foi registrado." })).toBeVisible();

  await button.dblclick();
  await expect(page.getByText(/^Ponto registrado às \d{2}:\d{2}\.$/)).toBeVisible();
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  expect(posts).toHaveLength(2);
});
