// QA Frontend, firewood slice 1 (AC-1, AC-2). Copy into frontend/e2e/ to run.
import { expect, test } from "@playwright/test";

import { ME_ID, aRequest } from "@/features/procurement/test/factories";
import { aUser } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

for (const [label, unit] of [["m³", "cubic_meter"], ["Tonelada", "ton"]] as const) {
  test(`registers a Lenha request with no product in ${label}`, { tag: "@visual" }, async ({ page }) => {
    let body: Record<string, unknown> | null = null;
    const created = aRequest({ id: "new-id" });
    await page.clock.setFixedTime(new Date("2026-10-14T10:00:00-03:00"));
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn({ user: aUser({ id: ME_ID, name: "Zé (oficina)" }) }),
      "GET /purchase-requests/store-names": () => ({ status: 200, body: { data: [] } }),
      "GET /purchase-requests/person-names": () => ({ status: 200, body: { data: [] } }),
      "POST /purchase-requests": (request) => {
        body = request.postDataJSON();
        return { status: 201, body: { data: created } };
      },
      "GET /purchase-requests/*": () => ({ status: 200, body: { data: created } }),
    });
    await page.goto("/comercial/compras/pedidos/novo");
    await waitForHydration(page);

    await page.getByRole("textbox", { name: "Item ou serviço" }).fill("Lenha");
    await page.getByRole("textbox", { name: "Quantidade" }).fill("35");
    await page.getByRole("combobox", { name: "Unidade" }).click();
    // AC-1: "Metro linear" label, m³ and Tonelada present, no estéreo, list not filtered.
    await expect(page.getByRole("option", { name: "Metro linear" })).toBeVisible();
    await expect(page.getByRole("option", { name: "Metro", exact: true })).toHaveCount(0);
    await expect(page.getByRole("option", { name: /est[ée]reo/i })).toHaveCount(0);
    await expect(page.getByRole("option", { name: "Saco" })).toBeVisible();
    await expect(page.getByRole("option", { name: "m³" })).toBeVisible();
    await expect(page.getByRole("option", { name: "Tonelada" })).toBeVisible();
    await page.getByRole("option", { name: label, exact: true }).click();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.getByRole("button", { name: "Registrar pedido" }).click();
    await expect(page).toHaveURL(/\/comercial\/compras\/pedidos\/new-id$/);
    expect(body).toEqual({ item: "Lenha", quantity: "35", unit, requested_by: "Zé (oficina)" });
    expect(body).not.toHaveProperty("product_id");
  });
}
