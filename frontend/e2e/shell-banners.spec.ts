import { expect, test } from "@playwright/test";

import { aFiscalProfile } from "@/features/fiscal/test/factories";
import { aCompany, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany } from "./support/mock-api";
import { openNotices } from "./support/notices";

const DAY = 86_400_000;

function expiresIn(days: number): string {
  return new Date(Date.now() + days * DAY).toISOString();
}

const PURGE = {
  status: "scheduled" as const,
  purge_at: "2099-01-10T12:00:00Z",
  requested_by: "u1",
  requested_by_name: "Lauro Tavares",
};

const ownerWithPurge = aCompany({ id: "b1", purge: PURGE });
const memberWithPurge = aCompany({
  id: "b2",
  purge: PURGE,
  membership: { member_id: "m-b2", role: "restricted", permissions: ["partner:read"], effective_permissions: ["partner:read"] },
});

test.describe("banners of the shell together", () => {
  test("stacks the purge banner and the offline notice without covering the page, and keeps the certificate in the bell", { tag: "@visual" }, async ({
    page,
    context,
  }) => {
    await storeActiveCompany(page, ownerWithPurge.id);
    await mockApi(page, {
      ...signedIn({ companies: [ownerWithPurge] }),
      "GET /fiscal-profile": () => ({
        status: 200,
        body: { data: aFiscalProfile({ certificate: { owner: "BOA SAFRA LTDA:11222333000181", expires_at: expiresIn(3.5) } }) },
      }),
    });
    await page.goto("/companhia");
    await waitForHydration(page);

    const purge = page.getByRole("status").filter({ hasText: "Esta companhia será apagada" });
    await expect(purge).toBeVisible();
    await expect(page.getByText(/Certificado digital/)).toHaveCount(0);
    await expect(purge.getByRole("button", { name: "Cancelar o pedido para apagar a companhia" })).toBeVisible();
    const notices = await openNotices(page, 1);
    await expect(notices).toContainText("Certificado digital vencendo");
    await expect(notices.getByRole("link", { name: /Certificado digital/ })).toHaveAttribute(
      "href",
      "/fiscal/perfil?certificado=enviar",
    );
    await page.keyboard.press("Escape");
    await expect(notices).toHaveCount(0);

    await context.setOffline(true);
    await expect(page.getByText("Sem conexão com a internet.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Dados da companhia" })).toBeVisible();
    const heading = await page.getByRole("heading", { level: 1 }).boundingBox();
    const box = await purge.boundingBox();
    expect(heading?.y ?? 0).toBeGreaterThanOrEqual((box?.y ?? 0) + (box?.height ?? 0) - 1);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await context.setOffline(false);
  });

  test("shows the destructive notice of an expired certificate on a page of another module", { tag: "@visual" }, async ({ page }) => {
    const company = aCompany({ id: "b3" });
    await storeActiveCompany(page, company.id);
    await mockApi(page, {
      ...signedIn({ companies: [company] }),
      "GET /fiscal-profile": () => ({
        status: 200,
        body: { data: aFiscalProfile({ certificate: { owner: "BOA SAFRA LTDA:11222333000181", expires_at: expiresIn(-3) } }) },
      }),
    });
    await page.goto("/parceiros");
    await waitForHydration(page);

    await expect(page.getByText(/Certificado digital/)).toHaveCount(0);
    const notices = await openNotices(page, 1);
    await expect(notices).toContainText("Certificado digital vencido");
    await expect(notices).toContainText("A companhia não pode emitir notas fiscais.");
    await expect(notices.getByRole("link", { name: /Certificado digital/ })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("shows a member the purge notice without the owner's button, and never asks for the fiscal profile", async ({
    page,
  }) => {
    await storeActiveCompany(page, memberWithPurge.id);
    const calls = await mockApi(page, signedIn({ companies: [memberWithPurge] }));
    await page.goto("/companhia");
    await waitForHydration(page);

    await expect(page.getByRole("status").filter({ hasText: "Esta companhia será apagada" })).toBeVisible();
    await expect(page.getByRole("button", { name: /Cancelar o pedido/ })).toHaveCount(0);
    expect(calls.filter((call) => call.includes("/fiscal-profile"))).toEqual([]);
  });

  test("shows no certificate notice and no error when the fiscal routes are off or refuse the owner", async ({
    page,
  }) => {
    const company = aCompany({ id: "b4" });
    await storeActiveCompany(page, company.id);
    await mockApi(page, {
      ...signedIn({ companies: [company] }),
      "GET /fiscal-profile": () => ({ status: 404, body: errorBody("not_found", "Registro não encontrado.") }),
      "GET /partners": () => ({ status: 200, body: pageOf([], 20) }),
    });
    await page.goto("/parceiros");
    await waitForHydration(page);

    await expect(page.getByRole("heading", { level: 1, name: "Parceiros" })).toBeVisible();
    await openNotices(page, 0);
    await expect(page.getByText("Nenhum aviso.")).toBeVisible();
    await expect(page.getByText(/certificado digital/i)).toHaveCount(0);
    await expect(page.getByRole("alert").filter({ hasText: /\S/ }).filter({ hasNotText: "SCVC Sistemas" })).toHaveCount(0);
    await expect(page.locator("[data-sonner-toast]")).toHaveCount(0);
  });
});
