import { expect, test } from "@playwright/test";

import { ME_ID, aRequest } from "@/features/procurement/test/factories";
import { aUser } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test("validates and registers a purchase request, accessible at every width", { tag: "@visual" }, async ({ page }) => {
  let body: unknown = null;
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

  const item = page.getByRole("textbox", { name: "Item ou serviço" });
  await expect(item).toBeVisible();
  await expect(page.getByRole("combobox", { name: "Solicitado por" })).toHaveValue("Zé (oficina)");
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

  await page.getByRole("button", { name: "Registrar pedido" }).click();
  await expect(page.getByText("Informe o item ou o serviço.")).toBeVisible();
  await expect(page.getByText("Informe uma quantidade maior que zero.")).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);

  await item.fill("Cimento CP-II 50 kg");
  await page.getByRole("textbox", { name: "Quantidade" }).fill("10");
  await page.getByRole("combobox", { name: "Unidade" }).click();
  await page.getByRole("option", { name: "Saco" }).click();
  await page.getByRole("button", { name: "Registrar pedido" }).click();

  await expect(page).toHaveURL(/\/comercial\/compras\/pedidos\/new-id$/);
  expect(body).toEqual({ item: "Cimento CP-II 50 kg", quantity: "10", unit: "bag", requested_by: "Zé (oficina)" });
});
