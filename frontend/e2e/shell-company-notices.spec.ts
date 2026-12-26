import { expect, test } from "@playwright/test";

import { aCompany, aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany } from "./support/mock-api";

const PURGE = {
  status: "scheduled" as const,
  purge_at: "2099-01-10T12:00:00Z",
  requested_by: "u1",
  requested_by_name: "Lauro Tavares",
};

test.describe("company notices in the shell", () => {
  test("shows every member the company to be erased, on every page, without the owner's button", { tag: "@visual" }, async ({ page }) => {
    const member = aCompany({
      id: "c1",
      purge: PURGE,
      membership: { member_id: "m2", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
    });
    await mockApi(page, signedIn({ companies: [member] }));
    await storeActiveCompany(page, "c1");

    await page.goto("/companhia");

    const banner = page.getByRole("status").filter({ hasText: "Esta companhia será apagada" });
    await expect(banner).toHaveText("Esta companhia será apagada em 10/01/2099 às 09:00.");
    await expect(page.getByRole("button", { name: /Cancelar o pedido/ })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("lets an owner cancel the request from the banner", { tag: "@visual" }, async ({ page }) => {
    const owner = aCompany({ id: "c1", purge: PURGE });
    let canceled = false;
    await mockApi(page, {
      ...signedIn({ companies: [owner] }),
      "GET /company": () => ({ status: 200, body: { data: canceled ? { ...owner, purge: null } : owner } }),
      "POST /company/purge/cancel": () => {
        canceled = true;
        return {
          status: 200,
          body: {
            data: {
              id: "p1",
              company_id: "c1",
              requested_by: "u1",
              channel: "whatsapp",
              status: "canceled",
              purge_at: PURGE.purge_at,
              canceled_by: "u1",
              created_at: "2099-01-09T12:00:00Z",
            },
          },
        };
      },
    });
    await storeActiveCompany(page, "c1");
    await page.goto("/companhia");

    await page.getByRole("button", { name: "Cancelar o pedido para apagar a companhia" }).click();
    const dialog = page.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Cancelar pedido" }).click();

    await expect(page.getByText("Pedido cancelado.")).toBeVisible();
    await expect(page.getByText(/Esta companhia será apagada/)).toHaveCount(0);
  });

  test("offers the removed companies and the exported data only when there is something to show", async ({ page }) => {
    const owner = aCompany({ id: "c1" });
    await mockApi(page, {
      ...signedIn({ companies: [owner] }),
      "GET /companies": (request) =>
        new URL(request.url()).searchParams.get("removed") === "true"
          ? { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: 1 } } }
          : { status: 200, body: pageOf([owner]) },
      "GET /company-exports": () => ({
        status: 200,
        body: pageOf([{ id: "e1", company_name: "Fazenda Antiga", status: "ready", size_bytes: 1_048_576 }]),
      }),
      "GET /me": () => ({ status: 200, body: { data: aUser() } }),
    });
    await storeActiveCompany(page, "c1");
    await page.goto("/companhia");

    await page.getByRole("button", { name: /Cerealista Boa Safra/ }).click();
    await expect(page.getByRole("button", { name: "Companhias removidas" })).toBeVisible();
    await page.keyboard.press("Escape");

    await page.getByRole("button", { name: "Lauro" }).click();
    await expect(page.getByRole("menuitem", { name: "Dados exportados" })).toHaveAttribute(
      "href",
      "/companhias/exportacoes",
    );
  });
});
