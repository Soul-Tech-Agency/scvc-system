import { expect, test } from "@playwright/test";

import { aUser } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test.describe("Alterar e-mail ou celular", () => {
  test("changes the e-mail with a code and shows it once the profile has it", { tag: "@visual" }, async ({ page }) => {
    let confirmed = false;
    const handlers = signedIn();
    await storeActiveCompany(page, owner.id);
    const calls = await mockApi(page, {
      ...handlers,
      "GET /me": () => ({
        status: 200,
        body: { data: aUser(confirmed ? { email: "nova@fazenda.com.br" } : {}) },
      }),
      "POST /me/contact-changes": () => ({
        status: 202,
        body: {
          data: {
            id: "cc1",
            channel: "email",
            destination: "nova@fazenda.com.br",
            created_at: "2026-10-15T10:00:00Z",
          },
        },
      }),
      "POST /auth/contact-changes": () => {
        confirmed = true;
        return {
          status: 200,
          body: { data: { channel: "email", destination: "nova@fazenda.com.br" } },
        };
      },
    });
    await page.goto("/perfil");

    const change = page.getByRole("button", { name: "Alterar e-mail" });
    await expect(change).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await waitForHydration(page);
    await change.click();
    const first = page.getByRole("dialog", { name: "Alterar e-mail" });
    await expect(first.getByRole("textbox", { name: "Novo e-mail" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await first.getByRole("textbox", { name: "Novo e-mail" }).fill("nova@fazenda.com.br");
    await first.getByRole("button", { name: "Receber código" }).click();

    const second = page.getByRole("dialog", { name: "Confirme o novo e-mail" });
    await expect(second.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.type("012345");

    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByText("E-mail alterado.")).toBeVisible();
    await expect(page.getByText("nova@fazenda.com.br").first()).toBeVisible();
    expect(calls).toContain("POST /auth/contact-changes");
  });

  test("opens the celular dialog accessibly", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, owner.id);
    await mockApi(page, signedIn());
    await page.goto("/perfil");

    await waitForHydration(page);
    await page.getByRole("button", { name: "Alterar celular" }).click();
    const dialog = page.getByRole("dialog", { name: "Alterar celular" });
    await expect(dialog.getByRole("textbox", { name: "Novo celular" })).toBeFocused();
    await dialog.getByRole("button", { name: "Já tenho um código" }).click();
    await expect(page.getByRole("dialog", { name: "Confirme o novo celular" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await page.keyboard.press("Escape");
    await expect(page.getByRole("button", { name: "Alterar celular" })).toBeFocused();
  });
});
