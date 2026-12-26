import { expect, test } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, signedOut, storeActiveCompany } from "./support/mock-api";

test.describe("Licenças de terceiros", () => {
  test("shows the HEIC converter's libraries and both license texts, accessible and without sideways scroll", { tag: "@visual" }, async ({ page }) => {
    await mockApi(page, signedOut);
    await page.goto("/licencas");
    await waitForHydration(page);

    await expect(page).toHaveTitle("Licenças de terceiros · SCVC Sistemas");
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Licenças de terceiros");
    for (const name of ["heic-to 1.6.7", "libheif 1.23.7", "libde265 1.0.16"]) {
      await expect(page.getByRole("heading", { level: 3, name })).toBeVisible();
    }
    await page.getByText("GNU Lesser General Public License, versão 3", { exact: true }).click();
    await page.getByText("GNU General Public License, versão 3", { exact: true }).click();
    await expect(page.getByText(/This version of the GNU Lesser General Public License incorporates/)).toBeVisible();
    await expect(page.getByText("END OF TERMS AND CONDITIONS")).toBeVisible();

    await page.mouse.move(0, 0);
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("serves the notice and the license texts as files", async ({ request }) => {
    for (const [path, heading] of [
      ["/licenses/heic-to.txt", "heic-to 1.6.7"],
      ["/licenses/lgpl-3.0.txt", "GNU LESSER GENERAL PUBLIC LICENSE"],
      ["/licenses/gpl-3.0.txt", "GNU GENERAL PUBLIC LICENSE"],
    ] as const) {
      const response = await request.get(path);
      expect(response.status()).toBe(200);
      expect(await response.text()).toContain(heading);
    }
  });

  test("is reached from the user menu", async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, signedIn());
    await page.goto("/perfil");
    await waitForHydration(page);
    await expect(page.getByRole("heading", { level: 1, name: "Meu perfil" })).toBeVisible();

    await page.locator("header").getByRole("button", { name: "Lauro" }).click();
    await page.getByRole("menuitem", { name: "Licenças de terceiros" }).click();

    await expect(page).toHaveURL(/\/licencas$/);
    await expect(page.getByRole("heading", { level: 1, name: "Licenças de terceiros" })).toBeVisible();
  });
});
