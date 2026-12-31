import { expect, test, type Page } from "@playwright/test";

import { wcagViolations as wcagViolationsOfPage, waitForAnimations } from "./support/axe";
import { openInteractivePage, startInteractiveServer } from "./support/interactive-page";

test.beforeAll(async () => {
  await startInteractiveServer("dialogs");
});

const PERMISSIONS_BLOCK = "[data-fixture='permissions']";

function wcagViolations(page: Page) {
  return wcagViolationsOfPage(page, { exclude: [PERMISSIONS_BLOCK] });
}

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

async function open(page: Page, scenario?: string) {
  await openInteractivePage(page, "dialogs", { search: scenario ? `?cenario=${scenario}` : "" });
  await expect(page.getByRole("heading", { name: "Componentes" })).toBeVisible();
}

async function confirmed(page: Page) {
  return page.evaluate(() => window.confirmed ?? []);
}

test.describe("ConfirmDialog", () => {
  test("opens on Cancelar, keeps the focus inside, and closes with Esc returning to the opener", async ({ page }) => {
    await open(page);
    const opener = page.getByRole("button", { name: "Remover João" });

    await opener.focus();
    await page.keyboard.press("Enter");

    const dialog = page.getByRole("alertdialog", { name: "Remover o parceiro João da Silva?" });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText("Esta ação não pode ser desfeita.");
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Remover", exact: true })).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(dialog.getByRole("button", { name: "Remover", exact: true })).toBeFocused();
    await page.keyboard.press("Escape");

    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();
    expect(await confirmed(page)).toEqual([]);
  });

  test("does not close when the person clicks outside", async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Remover João" }).click();
    const dialog = page.getByRole("alertdialog");

    await page.mouse.click(5, 5);

    await expect(dialog).toBeVisible();
  });

  test("shows the pending label, ignores Esc, and returns the focus to the opener on success", async ({ page }) => {
    await open(page, "pendente");
    const opener = page.getByRole("button", { name: "Remover João" });
    await opener.click();
    const dialog = page.getByRole("alertdialog");

    await dialog.getByRole("button", { name: "Remover", exact: true }).click();

    await expect(dialog.getByRole("button", { name: "Removendo…" })).toBeDisabled();
    await expect(dialog.getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await page.keyboard.press("Escape");
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Removendo…" })).toBeDisabled();
    await page.evaluate(() => window.releaseConfirm?.());
    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();
    expect(await confirmed(page)).toEqual(["simple"]);
  });

  test("keeps the keyboard inside the dialog after the request fails", async ({ page }) => {
    await open(page, "500");
    await page.getByRole("button", { name: "Remover João" }).click();
    const dialog = page.getByRole("alertdialog");
    await dialog.getByRole("button", { name: "Remover", exact: true }).focus();

    await page.keyboard.press("Enter");

    await expect(dialog.getByRole("button", { name: "Remover", exact: true })).toBeEnabled();
    await expect(dialog).toBeVisible();
    const inside = await page.evaluate(() => {
      const active = document.activeElement;
      return Boolean(active?.closest("[role='alertdialog']"));
    });
    expect(inside, "the focus left the dialog when the confirm button was disabled and enabled again").toBe(true);
  });

  test("shows an error that its spec does not name as a toast over the open dialog", async ({ page }) => {
    await open(page, "500");
    await page.getByRole("button", { name: "Remover João" }).click();
    const dialog = page.getByRole("alertdialog");

    await dialog.getByRole("button", { name: "Remover", exact: true }).click();

    await expect(page.locator("[data-sonner-toast]").filter({ hasText: "Erro interno. Tente novamente." })).toBeVisible();
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole("alert")).toHaveCount(0);
  });

  test("keeps the confirm disabled until the typed text matches, ignoring case and spaces, and confirms with Enter", async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Apagar companhia" }).click();
    const dialog = page.getByRole("alertdialog");
    const confirm = dialog.getByRole("button", { name: "Apagar companhia" });
    const field = dialog.getByRole("textbox", { name: "Para confirmar, digite Cerealista Boa Safra" });

    await expect(confirm).toBeDisabled();
    await field.fill("cerealista boa");
    await expect(confirm).toBeDisabled();
    await field.fill("  CEREALISTA boa safra ");
    await expect(confirm).toBeEnabled();
    await field.press("Enter");

    await expect(dialog).toBeHidden();
    expect(await confirmed(page)).toEqual(["strong"]);
  });

  test("simple dialog has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Remover João" }).click();
    await expect(page.getByRole("alertdialog")).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("strong dialog has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Apagar companhia" }).click();
    await expect(page.getByRole("alertdialog")).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("dialog with the API message has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page, "regra");
    await page.getByRole("button", { name: "Remover João" }).click();
    const dialog = page.getByRole("alertdialog");
    await dialog.getByRole("button", { name: "Remover", exact: true }).click();
    await expect(dialog.getByRole("button", { name: "Remover", exact: true })).toBeEnabled();

    expect(await wcagViolations(page)).toEqual([]);
  });

  test("stacks the buttons with the confirm on top below 640 px", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await open(page);
    await page.getByRole("button", { name: "Remover João" }).click();
    const dialog = page.getByRole("alertdialog");
    await waitForAnimations(page);

    const confirm = await dialog.getByRole("button", { name: "Remover", exact: true }).boundingBox();
    const cancel = await dialog.getByRole("button", { name: "Cancelar" }).boundingBox();

    expect(confirm?.y ?? 0).toBeLessThan(cancel?.y ?? 0);
    expect(confirm?.height).toBeGreaterThanOrEqual(43.99);
    expect(cancel?.height).toBeGreaterThanOrEqual(43.99);
    const box = await dialog.boundingBox();
    expect((box?.x ?? -1) >= 0 && (box?.x ?? 0) + (box?.width ?? 0) <= 360).toBe(true);
  });

  test("dialog at 360 px in dark mode has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page);
    await page.getByRole("button", { name: "Apagar companhia" }).click();
    await expect(page.getByRole("alertdialog")).toBeVisible();

    expect(await wcagViolations(page)).toEqual([]);
  });
});

test.describe("a long dialog on a short screen", () => {
  for (const viewport of [
    { width: 360, height: 568 },
    { width: 320, height: 256 },
  ]) {
    test(`stays inside a ${viewport.width}×${viewport.height} screen and scrolls to its buttons`, async ({ page }) => {
      await page.setViewportSize(viewport);
      await open(page, "longo");
      await page.getByRole("button", { name: "Estornar compra" }).click();
      const dialog = page.getByRole("alertdialog", { name: "Estornar a compra de Soja?" });
      await expect(dialog).toBeVisible();
      await waitForAnimations(page);

      const box = await dialog.boundingBox();
      expect(box?.y ?? -1).toBeGreaterThanOrEqual(0);
      expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(viewport.height);
      expect(await dialog.evaluate((element) => element.scrollHeight > element.clientHeight)).toBe(true);

      await dialog.getByRole("textbox", { name: "Para confirmar, digite ESTORNAR" }).fill("estornar");
      const confirm = dialog.getByRole("button", { name: "Estornar", exact: true });
      await confirm.focus();
      await expect(confirm).toBeInViewport({ ratio: 1 });
      await page.keyboard.press("Enter");
      await expect(dialog).toBeHidden();
      expect(await confirmed(page)).toEqual(["long"]);
    });
  }
});

test.describe("TwoStepDialog", () => {
  test("starts on the first control, announces step 2, moves the focus, and goes back with the link", async ({ page }) => {
    await open(page);
    const opener = page.getByRole("button", { name: "Alterar e-mail" });
    await opener.click();

    const dialog = page.getByRole("dialog", { name: "Alterar e-mail" });
    await expect(dialog.getByLabel("Novo e-mail")).toBeFocused();
    await dialog.getByLabel("Novo e-mail").fill("novo@fazenda.com.br");
    await dialog.getByRole("button", { name: "Receber código" }).click();

    const second = page.getByRole("dialog", { name: "Confirme o novo e-mail" });
    await expect(second).toBeVisible();
    await expect(second.getByLabel("Código de 6 dígitos")).toBeFocused();
    await expect(second.locator("[aria-live='polite']")).toHaveText("Passo 2 de 2");
    await expect(second).toContainText("novo@fazenda.com.br");
    await second.getByRole("button", { name: "Corrigir o e-mail" }).click();

    await expect(page.getByRole("dialog", { name: "Alterar e-mail" }).getByLabel("Novo e-mail")).toBeFocused();
    await expect(page.getByRole("dialog").locator("[aria-live='polite']")).toHaveText("Passo 1 de 2");
  });

  test("closes with Esc in any step and returns the focus to the opener", async ({ page }) => {
    await open(page);
    const opener = page.getByRole("button", { name: "Alterar e-mail" });
    await opener.focus();
    await page.keyboard.press("Enter");
    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByRole("dialog", { name: "Confirme o novo e-mail" })).toBeVisible();

    await page.keyboard.press("Escape");

    await expect(page.getByRole("dialog")).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test("keeps the focus inside the dialog with Tab and Shift+Tab", async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Alterar e-mail" }).click();
    await expect(page.getByLabel("Novo e-mail")).toBeFocused();

    const seen = new Set<string>();
    for (let step = 0; step < 8; step += 1) {
      await page.keyboard.press("Tab");
      seen.add(
        await page.evaluate(() => {
          const active = document.activeElement;
          return active?.closest("[role='dialog']") ? (active.textContent?.trim() || active.id || active.tagName) : "OUTSIDE";
        }),
      );
    }
    expect(seen.has("OUTSIDE")).toBe(false);
  });

  test("step 1 and step 2 have no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Alterar e-mail" }).click();
    await expect(page.getByRole("dialog", { name: "Alterar e-mail" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("button", { name: "Receber código" }).click();
    await expect(page.getByRole("dialog", { name: "Confirme o novo e-mail" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("makes the back link 44 px high on a phone and at least 24 px elsewhere", async ({ page }) => {
    await open(page);
    await page.getByRole("button", { name: "Alterar e-mail" }).click();
    await page.getByRole("button", { name: "Receber código" }).click();

    const box = await page.getByRole("button", { name: "Corrigir o e-mail" }).boundingBox();
    expect(box?.height).toBeGreaterThanOrEqual(isPhone(page) ? 44 : 24);
  });
});

test.describe("AsyncCombobox", () => {
  test("never lets fast keys choose an option of the older list that does not match what was typed", async ({ page }) => {
    await open(page);
    const trigger = page.getByRole("combobox", { name: "Produto", exact: true });
    await trigger.click();
    await expect(page.getByRole("option")).toHaveCount(20);

    await page.keyboard.type("Produto 9");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");

    await expect(trigger).toHaveText("Produto 9");
  });

  test("filters options listed on the page on each keystroke, so fast keys choose what was typed", async ({ page }) => {
    await open(page);
    await page.getByRole("combobox", { name: "Cultura: Todas" }).click();
    await expect(page.getByRole("option")).toHaveCount(5);

    await page.keyboard.type("mi");
    await page.keyboard.press("ArrowDown");
    await page.keyboard.press("Enter");

    await expect(page.getByRole("combobox", { name: "Cultura: Milho" })).toBeVisible();
  });

  test("opens with the keyboard on the search box, filters, announces the count, chooses with Enter, and returns the focus", async ({ page }) => {
    test.skip(isPhone(page), "the phone opens a sheet; see the phone test");
    await open(page);
    const trigger = page.getByRole("combobox", { name: "Produto", exact: true });

    await trigger.focus();
    await page.keyboard.press("Enter");
    const search = page.getByRole("combobox", { name: "Buscar produto" });
    await expect(search).toBeFocused();
    await expect(page.getByRole("option")).toHaveCount(20);
    await expect(page.getByText("Digite para encontrar outros.")).toBeVisible();
    await page.keyboard.type("Produto 2");
    await expect(page.getByRole("option")).toHaveCount(7);
    await expect(page.locator("[aria-live='polite']").filter({ hasText: "7 produtos" })).toHaveCount(1);
    await expect(page.getByText("Digite para encontrar outros.")).toHaveCount(0);
    await expect(page.getByRole("option", { name: /^Produto 2 / })).toHaveAttribute("aria-selected", "true");
    await page.keyboard.press("Enter");

    await expect(trigger).toHaveText("Produto 2");
    await expect(trigger).toBeFocused();
    await expect(trigger).toHaveAttribute("title", "Produto 2");
    await expect(page.getByRole("button", { name: "Limpar produto" })).toBeVisible();
  });

  test("closes with Esc without choosing and clears with its own button", async ({ page }) => {
    test.skip(isPhone(page), "the phone opens a sheet; see the phone test");
    await open(page);
    const trigger = page.getByRole("combobox", { name: "Produto", exact: true });
    await trigger.click();
    await page.getByRole("option", { name: /^Produto 3 / }).click();
    await expect(trigger).toHaveText("Produto 3");

    await trigger.press("Enter");
    await page.keyboard.press("Escape");
    await expect(page.getByRole("option")).toHaveCount(0);
    await expect(trigger).toBeFocused();
    await expect(trigger).toHaveText("Produto 3");

    await page.getByRole("button", { name: "Limpar produto" }).click();
    await expect(trigger).toHaveText("Escolha o produto");
    await expect(page.getByRole("button", { name: "Limpar produto" })).toHaveCount(0);
    await expect(trigger).toBeFocused();
  });

  test("says when nothing was found and offers to register", async ({ page }) => {
    test.skip(isPhone(page), "the phone opens a sheet; see the phone test");
    await open(page);
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();

    await page.keyboard.type("zzz");

    await expect(page.getByText("Nenhum produto encontrado.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Cadastrar produto" })).toBeVisible();
  });

  test("offers to try again when the list fails", async ({ page }) => {
    test.skip(isPhone(page), "the phone opens a sheet; see the phone test");
    await open(page, "erro-lista");
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();

    await page.getByRole("option", { name: "Não foi possível carregar. Tentar de novo." }).click();

    await expect(page.getByRole("option", { name: /^Produto 1 / })).toBeVisible();
  });

  test("shows three skeleton options while loading", async ({ page }) => {
    test.skip(isPhone(page), "the phone opens a sheet; see the phone test");
    await open(page, "carregando");
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();

    await expect(page.getByTestId("combobox-skeleton")).toHaveCount(3);
    await expect(page.getByText("Carregando…")).toBeAttached();
  });

  test("the open list has no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "the phone opens a sheet; see the phone test");
    await open(page);
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await expect(page.getByRole("option")).toHaveCount(20);

    expect(await wcagViolationsOfPage(page, { exclude: [PERMISSIONS_BLOCK] })).toEqual([]);
  });

  test("the placeholder of the open picker reaches 4.5:1 in dark mode", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "the phone opens a sheet; see the phone test");
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page);
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await expect(page.getByRole("option")).toHaveCount(20);

    expect(await wcagViolationsOfPage(page, { exclude: [PERMISSIONS_BLOCK] })).toEqual([]);
  });

  test("shows the hover of the picker on its border in dark mode and keeps its tint", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "a phone has no hover");
    await page.emulateMedia({ colorScheme: "dark" });
    await open(page);
    const trigger = page.getByRole("combobox", { name: "Produto", exact: true });
    const look = () =>
      trigger.evaluate((element) => {
        const style = getComputedStyle(element);
        return { border: style.borderTopColor, background: style.backgroundColor };
      });

    await page.mouse.move(0, 0);
    const before = await look();
    await trigger.hover();
    await expect.poll(async () => (await look()).border).not.toBe(before.border);

    expect((await look()).background).toBe(before.background);
  });

  test("opens as a bottom sheet on a phone, with the search focused and 44 px options", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await open(page);

    await page.getByRole("combobox", { name: "Produto", exact: true }).click();

    const sheet = page.getByRole("dialog", { name: "Produto" });
    await expect(sheet).toBeVisible();
    await expect(sheet.getByRole("combobox", { name: "Buscar produto" })).toBeFocused();
    const option = await sheet.getByRole("option").first().boundingBox();
    expect(option?.height).toBeGreaterThanOrEqual(43.99);
    expect(await wcagViolations(page)).toEqual([]);
    await sheet.getByRole("option", { name: /^Produto 4 / }).click();
    await expect(page.getByRole("combobox", { name: "Produto", exact: true })).toHaveText("Produto 4");
  });

  test("has a search box of 44 px in the phone sheet", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await open(page);
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();

    const search = await page.getByRole("dialog").getByRole("combobox", { name: "Buscar produto" }).boundingBox();

    expect(search?.height).toBeGreaterThanOrEqual(43.99);
  });

  test("keeps the clear button 44 px and apart from the trigger on a phone", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 800 });
    await open(page);
    await page.getByRole("combobox", { name: "Produto", exact: true }).click();
    await page.getByRole("dialog").getByRole("option", { name: /^Produto 4 / }).click();

    const clear = await page.getByRole("button", { name: "Limpar produto" }).boundingBox();
    const trigger = await page.getByRole("combobox", { name: "Produto", exact: true }).boundingBox();
    expect(clear?.width).toBeGreaterThanOrEqual(43.99);
    expect(clear?.height).toBeGreaterThanOrEqual(43.99);
    expect((clear?.y ?? 0) + (clear?.height ?? 0)).toBeLessThanOrEqual((trigger?.y ?? 0) + (trigger?.height ?? 0) + 1);
  });

  for (const width of [360, 1280]) {
    test(`keeps the clear button off the arrows at ${width} px`, async ({ page }) => {
      await page.setViewportSize({ width, height: 800 });
      await open(page);
      const trigger = page.getByRole("combobox", { name: "Produto", exact: true });
      await trigger.click();
      await page.getByRole("option", { name: /^Produto 4 / }).click();

      const clear = (await page.getByRole("button", { name: "Limpar produto" }).locator("svg").boundingBox())!;
      const arrows = (await trigger.locator("svg").last().boundingBox())!;
      expect(clear.x + clear.width).toBeLessThanOrEqual(arrows.x);
    });
  }
});

test.describe("badges and the permission matrix", () => {
  test("show every badge with an icon and a word, with no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    await open(page);

    for (const label of ["Cliente", "Restringido", "Dono", "No estoque", "Aguardando vínculo", "Recusado pelo estoque"]) {
      const badge = page.locator("[data-slot='badge']").filter({ hasText: label });
      await expect(badge.locator("svg")).toHaveAttribute("aria-hidden", "true");
    }
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("explain a disabled permission in text under the matrix, not only in a tooltip", async ({ page }) => {
    test.skip(isPhone(page), "the tooltip is for desktop");
    await open(page);

    await expect(page.getByText("Você só pode liberar permissões que você mesmo tem.")).toBeVisible();
    const disabled = page.getByRole("checkbox", { name: "Remover Parceiros" });
    await expect(disabled).toBeDisabled();
    await expect(disabled).toBeChecked();
    await expect(page.getByRole("checkbox", { name: "Editar Parceiros" })).toBeDisabled();
    await expect(page.getByRole("checkbox", { name: "Criar Parceiros" })).toBeEnabled();
  });

  test("has no WCAG 2.2 AA violations apart from the inactive choices, which WCAG exempts from contrast", { tag: "@visual" }, async ({ page }) => {
    await open(page);

    expect(
      await wcagViolationsOfPage(page, { exclude: [".opacity-50", "[data-slot='checkbox']:disabled"] }),
    ).toEqual([]);
  });

  test("show the tooltip on a disabled cell with no WCAG 2.2 AA violations", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "the tooltip is for desktop");
    await open(page);

    await page.getByRole("checkbox", { name: "Editar Parceiros" }).locator("xpath=..").hover();

    await expect(page.getByRole("tooltip")).toHaveText("Você só pode liberar permissões que você mesmo tem.");
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("names the fiscal resources with their pt-BR labels", async ({ page }) => {
    test.skip(isPhone(page), "the table is for desktop");
    await open(page);

    await expect(page.getByRole("rowheader", { name: "Notas fiscais" })).toBeVisible();
    await expect(page.getByRole("rowheader", { name: "Regras fiscais" })).toBeVisible();
  });
});
