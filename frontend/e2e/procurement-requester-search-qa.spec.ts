import { expect, test } from "@playwright/test";

import { ME_ID, aListItem } from "@/features/procurement/test/factories";
import { aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test("requester filter searches on the server (trimmed, debounced, loading cue) and stays accessible", { tag: "@visual" }, async ({ page }, info) => {
  test.skip(info.project.name !== "desktop", "combobox is inside the phone sheet; desktop only");
  const terms: string[] = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ user: aUser({ id: ME_ID, name: "Zé (oficina)" }) }),
    "GET /purchase-requests/store-names": () => ({ status: 200, body: { data: [] } }),
    "GET /purchase-requests/person-names": async (request) => {
      const term = new URL(request.url()).searchParams.get("search") ?? new URL(request.url()).searchParams.get("q") ?? "";
      terms.push(term);
      if (term === "") return { status: 200, body: { data: ["Ana", "Zulmira"] } };
      await new Promise((r) => setTimeout(r, 700));
      if (term.startsWith("zul")) return { status: 200, body: { data: ["Zulmira"] } };
      return { status: 200, body: { data: [] } };
    },
    "GET /purchase-requests": () => ({ status: 200, body: pageOf([aListItem()]) }),
  });
  await page.goto("/comercial/compras/pedidos");
  await waitForHydration(page);
  const trigger = page.getByRole("combobox", { name: "Solicitado por" });
  await trigger.click();
  await expect(page.getByRole("option", { name: "Zulmira" })).toBeVisible();
  await expect(page.getByRole("option", { name: /Meus pedidos/ })).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);

  const search = page.getByRole("combobox", { name: "Buscar quem pediu" });
  await search.fill("  zul  ");
  await expect(page.locator("[cmdk-list][aria-busy='true']")).toBeVisible();
  await expect(page.getByRole("option", { name: /Meus pedidos/ })).toHaveCount(0);
  await expect(page.locator("[cmdk-list]:not([aria-busy='true'])")).toBeVisible();
  expect(terms.filter((t) => t !== "")).toEqual(["zul"]);
  await expect(page.getByRole("option", { name: "Zulmira" })).toBeVisible();
  await expect(page.getByRole("option", { name: "Ana" })).toHaveCount(0);

  await search.fill("xyz");
  await expect(page.getByText("Nenhum nome encontrado.")).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

  await search.fill("zul");
  await expect(page.getByRole("option", { name: "Zulmira" })).toBeVisible();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(page).toHaveURL(/solicitante=Zulmira/);
});
