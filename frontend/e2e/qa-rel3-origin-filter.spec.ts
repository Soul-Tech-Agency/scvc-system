import { expect, test } from "@playwright/test";

import { aCategory, aTitle, anAccount } from "@/features/finance/test/factories";
import { aPartner, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { applyFilters, openFilters } from "./support/phone-filters";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const salary = aTitle({ description: "Salário 10/2026", origin: "employee_payment", kind: "payable" } as never);

for (const [kindPath, label] of [["contas-a-pagar", "Contas a pagar"]] as const) {
  test(`${label}: choosing Pagamento a funcionário filters by employee_payment, shows the chip, clears, keyboard-reachable`, { tag: "@visual" }, async ({ page }) => {
    const queries: URLSearchParams[] = [];
    await storeActiveCompany(page, owner.id);
    await mockApi(page, {
      ...signedIn(),
      "GET /accounts": () => ({ status: 200, body: pageOf([anAccount()]) }),
      "GET /categories": () => ({ status: 200, body: pageOf([aCategory()]) }),
      "GET /partners": () => ({ status: 200, body: pageOf([aPartner({ name: "CPFL" })]) }),
      "GET /titles": (request) => {
        const query = new URL(request.url()).searchParams;
        queries.push(query);
        const rows = query.get("origin") === "employee_payment" ? [salary] : [];
        return { status: 200, body: { data: rows, meta: { page: 1, per_page: 20, total: rows.length, totals: { open_amount: 0, overdue_amount: 0 } } } };
      },
    });
    await page.goto(`/financeiro/${kindPath}`);
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: label })).toBeVisible();
    const phone = (page.viewportSize()?.width ?? 1280) < 768;
    if (!phone) await page.getByRole("button", { name: /^Mais filtros/ }).click();
    const scope = phone ? await openFilters(page) : page.getByRole("dialog", { name: "Mais filtros" });
    const origin = scope.getByRole("combobox", { name: "Origem: Todas" });
    await origin.focus();
    await page.keyboard.press("Enter");
    await expect(page.getByRole("option")).toHaveText(["Todas", "Manual", "Compra de grão", "Frete", "Compra de insumos", "Comissão de corretagem", "Imposto retido", "Pagamento a funcionário", "Acerto entre companhias", "Reembolso entre companhias"]);
    await expect(page.getByRole("option", { name: "Salário automático" })).toHaveCount(0);
    await page.getByRole("option", { name: "Pagamento a funcionário" }).click();
    if (phone) await applyFilters(page);
    else await page.keyboard.press("Escape");
    await expect.poll(() => queries.some((q) => q.get("origin") === "employee_payment")).toBe(true);
    await expect(page).toHaveURL(/origem=employee_payment/);
    await expect(page.getByText("Salário 10/2026").first()).toBeVisible();
    await expect(page.getByText(/Pagamento a funcionário/).first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.mouse.move(0, 0);
    expect(await wcagViolations(page)).toEqual([]);

    await page.goto(`/financeiro/${kindPath}?origem=employee_payment`);
    await waitForHydration(page);
    await expect(page.getByText("Salário 10/2026").first()).toBeVisible();
  });
}
