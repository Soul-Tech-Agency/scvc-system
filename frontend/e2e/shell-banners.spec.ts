import { expect, test } from "@playwright/test";

import { aFiscalProfile } from "@/features/fiscal/test/factories";
import { aCompany, errorBody, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, signedIn, storeActiveCompany } from "./support/mock-api";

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
  test("stacks the purge banner, the certificate banner, and the offline notice without covering the page", { tag: "@visual" }, async ({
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
    const certificate = page.getByRole("status").filter({ hasText: "O certificado digital vence em" });
    await expect(purge).toBeVisible();
    await expect(certificate).toBeVisible();
    await expect(purge.getByRole("button", { name: "Cancelar o pedido para apagar a companhia" })).toBeVisible();
    await expect(certificate.getByRole("link", { name: "Enviar novo certificado" })).toHaveAttribute(
      "href",
      "/fiscal/perfil?certificado=enviar",
    );

    await context.setOffline(true);
    await expect(page.getByText("Sem conexão com a internet.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Dados da companhia" })).toBeVisible();
    const heading = await page.getByRole("heading", { level: 1 }).boundingBox();
    const lowest = Math.max(
      ...(await Promise.all([purge, certificate].map(async (banner) => {
        const box = await banner.boundingBox();
        return (box?.y ?? 0) + (box?.height ?? 0);
      }))),
    );
    expect(heading?.y ?? 0).toBeGreaterThanOrEqual(lowest - 1);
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

    const banner = page.getByRole("status").filter({ hasText: "O certificado digital venceu em" });
    await expect(banner).toContainText("e a companhia não pode emitir notas fiscais.");
    await expect(banner.getByRole("link", { name: "Enviar novo certificado" })).toBeVisible();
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
    await expect(page.getByText(/certificado digital/i)).toHaveCount(0);
    await expect(page.getByRole("alert").filter({ hasText: /\S/ }).filter({ hasNotText: "SCVC Sistemas" })).toHaveCount(0);
    await expect(page.locator("[data-sonner-toast]")).toHaveCount(0);
  });
});
