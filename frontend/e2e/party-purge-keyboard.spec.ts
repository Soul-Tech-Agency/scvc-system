import { expect, test, type Page } from "@playwright/test";

import { focusIndicatorProblems, waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { tabTo } from "./support/keyboard";
import { mockApi, storeActiveCompany } from "./support/mock-api";
import { PURGE_AT_TEXT, activePurgeApi, removedCompany, removedPurgeApi } from "./party-purge-mock";

async function focusProblem(page: Page): Promise<string | null> {
  return page.evaluate(() => {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || active === document.body) return "nothing has the focus";
    const candidates: Element[] = [active];
    let parent = active.parentElement;
    for (let depth = 0; depth < 3 && parent; depth += 1) {
      candidates.push(parent);
      parent = parent.parentElement;
    }
    const visible = candidates.some((element) => {
      const style = getComputedStyle(element);
      const shadow = style.boxShadow !== "none" && style.boxShadow !== "";
      const outline = style.outlineStyle !== "none" && Number.parseFloat(style.outlineWidth) > 0;
      return shadow || outline;
    });
    return visible ? null : `${active.tagName.toLowerCase()} "${active.textContent?.trim()}" shows no focus indicator`;
  });
}

test.describe("Apagar a companhia, keyboard only", () => {
  test("asks for the code by e-mail, confirms it, and cancels the request without the mouse", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi();
    await mockApi(page, handlers);

    await page.goto("/companhia/apagar");
    await waitForHydration(page);
    await expect(page.getByRole("radio", { name: "WhatsApp" })).toBeFocused();

    await page.keyboard.press("ArrowDown", { delay: 60 });
    await expect(page.getByRole("radio", { name: "E-mail" })).toBeChecked();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("link", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Receber código" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();
    await expect(page.getByText(/Enviamos um código de 6 dígitos para l•••@fazenda\.com\.br\./)).toBeVisible();
    await page.keyboard.type("012345");

    const heading = page.getByRole("heading", { level: 2, name: "Pedido registrado" });
    await expect(heading).toBeFocused();
    await expect(page.getByText(`A companhia será apagada em ${PURGE_AT_TEXT}.`, { exact: true })).toBeVisible();

    await page.keyboard.press("Tab");
    await expect(page.getByRole("button", { name: "Cancelar o pedido", exact: true })).toBeFocused();
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Cancelar pedido" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Enter");

    await expect(page.getByText("Pedido cancelado.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Receber código" })).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Apagar a companhia" })).toBeFocused();
  });

  test("goes back to the choice with the link of the code step, keeping the focus on the chosen option", async ({
    page,
  }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi();
    await mockApi(page, handlers);

    await page.goto("/companhia/apagar");
    await waitForHydration(page);
    await expect(page.getByRole("radio", { name: "WhatsApp" })).toBeFocused();
    await page.keyboard.press("ArrowDown", { delay: 60 });
    await expect(page.getByRole("radio", { name: "E-mail" })).toBeChecked();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();

    await tabTo(page, page.getByRole("button", { name: "Receber em outro lugar" }));
    expect(await focusProblem(page)).toBeNull();
    await page.keyboard.press("Enter");

    await expect(page.getByRole("radio", { name: "E-mail" })).toBeChecked();
    await expect(page.getByRole("radio", { name: "E-mail" })).toBeFocused();
  });

  test("shows a visible focus on every stop of the code step", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi();
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar?pedido=p1&canal=whatsapp");
    await waitForHydration(page);
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();

    expect(await focusIndicatorProblems(page, 5)).toEqual([]);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("returns the focus to the button that opened the cancel dialog when Escape closes it", async ({ page }) => {
    test.slow();
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi({}, { scheduled: true });
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar");
    await waitForHydration(page);

    const opener = page.getByRole("button", { name: "Cancelar o pedido", exact: true });
    await tabTo(page, opener);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await waitForAnimations(page);
    await page.keyboard.press("Escape");

    await expect(page.getByRole("alertdialog")).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test("cancels from the banner of the shell with the keyboard and the page returns to the explanation", async ({
    page,
  }) => {
    test.slow();
    await storeActiveCompany(page, "c1");
    const { handlers } = activePurgeApi({}, { scheduled: true });
    await mockApi(page, handlers);
    await page.goto("/companhia/apagar");
    await waitForHydration(page);

    const banner = page.getByRole("button", { name: "Cancelar o pedido para apagar a companhia" });
    await tabTo(page, banner);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Enter");

    await expect(page.getByText("Pedido cancelado.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Receber código" })).toBeVisible();
    await expect(banner).toHaveCount(0);
  });
});

test.describe("Companhias removidas, keyboard only", () => {
  test("cancels a request from the row's menu and returns the focus to the menu button on Escape", async ({
    page,
  }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = removedPurgeApi([
      removedCompany(),
      removedCompany({
        id: "r2",
        name: "Cerealista Antiga",
        document: "98765432000198",
        kind: "grain_merchant",
        purge: { status: "scheduled", purge_at: "2099-01-10T12:00:00Z", requested_by: "u1", requested_by_name: "Lauro Tavares" },
      }),
    ]);
    await mockApi(page, handlers);
    await page.goto("/companhias/removidas");
    await waitForHydration(page);

    const menu = page.getByRole("button", { name: "Ações de Cerealista Antiga" });
    await tabTo(page, menu);
    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Ver o pedido" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Cancelar o pedido" })).toBeFocused();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: "Cancelar o pedido para apagar Cerealista Antiga?" });
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await waitForAnimations(page);
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(menu).toBeFocused();

    await page.keyboard.press("Enter");
    await expect(page.getByRole("menuitem", { name: "Ver o pedido" })).toBeFocused();
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("menuitem", { name: "Cancelar o pedido" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Cancelar pedido" })).toBeFocused();
    await page.keyboard.press("Enter");

    await expect(page.getByText("Pedido cancelado.")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Companhias removidas" })).toBeFocused();
  });

  test("asks for the end of a removed company's data by keyboard from the row's button", async ({ page }) => {
    await storeActiveCompany(page, "c1");
    const { handlers } = removedPurgeApi();
    await mockApi(page, handlers);
    await page.goto("/companhias/removidas");
    await waitForHydration(page);

    await tabTo(page, page.getByRole("link", { name: "Apagar os dados de Fazenda Santa Luzia" }));
    expect(await focusProblem(page)).toBeNull();
    await page.keyboard.press("Enter");

    await expect(page.getByRole("heading", { level: 1, name: "Apagar os dados de Fazenda Santa Luzia" })).toBeVisible();
    await expect(page.getByRole("radio", { name: "WhatsApp" })).toBeFocused();
    await page.keyboard.press("Tab");
    await page.keyboard.press("Tab");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("textbox", { name: "Código de 6 dígitos" })).toBeFocused();
    await page.keyboard.type("012345");

    await expect(page.getByRole("heading", { level: 2, name: "Pedido registrado" })).toBeFocused();
  });
});
