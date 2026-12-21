import { expect, test, type Page } from "@playwright/test";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
import { openInteractivePage, startInteractiveServer } from "./support/interactive-page";

test.beforeAll(async () => {
  await startInteractiveServer("shared-blocks");
});

function isPhone(page: Page): boolean {
  return (page.viewportSize()?.width ?? 1280) < 768;
}

async function open(page: Page) {
  await openInteractivePage(page, "shared-blocks");
  await expect(page.getByRole("heading", { level: 1, name: "Blocos compartilhados" })).toBeVisible();
}

test.describe("shared blocks of the new modules", () => {
  test("pass axe and need no sideways scrolling", { tag: "@visual" }, async ({ page }) => {
    await open(page);

    expect(await wcagViolations(page)).toEqual([]);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
    ).toBeLessThanOrEqual(0);
  });

  test("show every focus stop with a visible ring", { tag: "@visual" }, async ({ page }) => {
    await open(page);

    expect(await focusIndicatorProblems(page, 30)).toEqual([]);
  });

  test("explain a value too large to show, in a tooltip on desktop and a popover on a phone", async ({ page }) => {
    await open(page);
    const exact = "Valor exato: 9223372036854775808 centavos (valor aproximado).";

    if (isPhone(page)) {
      const trigger = page.getByRole("button", { name: "Valor muito grande" }).first();
      expect((await trigger.boundingBox())?.height).toBeGreaterThanOrEqual(43.99);
      await trigger.click();
      await expect(page.getByRole("dialog")).toContainText(exact);
    } else {
      const trigger = page.getByText("Valor muito grande").first();
      await trigger.focus();
      await expect(page.getByRole("tooltip")).toContainText(exact);
    }
  });

  test("put the banner's action under the sentence, full width, on a phone", async ({ page }) => {
    await open(page);
    const action = page.getByRole("button", { name: "Cancelar o pedido" });
    const banner = page.getByRole("status").filter({ hasText: "Esta companhia será apagada" });
    const actionBox = await action.boundingBox();
    const textBox = await banner.getByText("Esta companhia será apagada").boundingBox();

    if (isPhone(page)) {
      expect(actionBox?.height).toBeCloseTo(44, 2);
      expect(actionBox?.y ?? 0).toBeGreaterThan(textBox?.y ?? 0);
    } else {
      expect(Math.abs((actionBox?.y ?? 0) - (textBox?.y ?? 0))).toBeLessThan(16);
    }
  });

  test("send a chosen file, a masked NCM, a grouped key, and refuse a value too large", async ({ page }) => {
    await open(page);

    await page.getByLabel("Arquivo do certificado").setInputFiles({
      name: "certificado-boasafra.pfx",
      mimeType: "application/x-pkcs12",
      buffer: Buffer.alloc(4_096, 1),
    });
    await expect(page.getByText("certificado-boasafra.pfx", { exact: true })).toBeVisible();
    await expect(page.getByText("(4 KB)")).toBeVisible();

    await page.getByLabel("NCM").fill("12019000");
    await expect(page.getByLabel("NCM")).toHaveValue("1201.90.00");
    const key = page.getByRole("textbox", { name: "Chave de acesso" });
    await key.fill("35261011222333000181550010000000121000000120");
    await expect(key).toHaveValue(
      "3526 1011 2223 3300 0181 5500 1000 0000 1210 0000 0120",
    );

    const amount = page.getByLabel("Valor");
    await amount.click();
    await page.keyboard.insertText("99999999999999999");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(amount).toHaveAccessibleDescription("Informe um valor de até R$ 100.000.000.000,00.");
    await expect(amount).toBeFocused();

    await amount.fill("");
    await amount.pressSequentially("12345");
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect.poll(() => page.evaluate(() => window.fiscalSubmitted)).toEqual({
      certificate: "certificado-boasafra.pfx",
      ncm: "12019000",
      accessKey: "35261011222333000181550010000000121000000120",
      amount: 12_345,
    });
  });

  test("refuse a file of another kind under the field", async ({ page }) => {
    await open(page);

    const input = page.getByLabel("Arquivo do certificado");
    await input.setInputFiles({ name: "certificado.zip", mimeType: "application/zip", buffer: Buffer.alloc(10, 1) });

    await expect(input).toHaveAccessibleDescription("Use o arquivo do certificado, com final .pfx ou .p12.");
    await expect(page.getByText("Nenhum arquivo escolhido")).toBeVisible();
  });

  test("keep the issue dialog open with what to do when the answer is unknown", { tag: "@visual" }, async ({ page }) => {
    await open(page);

    await page.getByRole("button", { name: "Emitir nota fiscal" }).click();
    const dialog = page.getByRole("dialog", { name: "Emitir nota fiscal" });
    await expect(dialog.getByRole("textbox", { name: "Informações adicionais (opcional)" })).toBeFocused();
    await expect(dialog).toContainText("A placa do caminhão ainda não vai na nota.");
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByRole("button", { name: "Emitir nota" }).click();

    await expect(dialog.getByRole("alert")).toContainText(
      "Não sabemos se a nota foi enviada. Confira as notas desta venda antes de tentar de novo.",
    );
    await dialog.getByRole("button", { name: "Conferir as notas" }).click();
    await expect(dialog).toBeHidden();
    await expect(page.getByRole("button", { name: "Emitir nota fiscal" })).toBeFocused();
  });

  test("truncate a long choice inside a narrow column of a picker", async ({ page }) => {
    await open(page);
    const picker = page.getByRole("combobox", { name: "Cultura" });
    const remove = page.getByRole("button", { name: "Remover" });
    await picker.scrollIntoViewIfNeeded();

    const width = page.viewportSize()?.width ?? 1280;
    const pickerBox = await picker.boundingBox();
    const removeBox = await remove.boundingBox();
    expect((pickerBox?.x ?? 0) + (pickerBox?.width ?? 0)).toBeLessThanOrEqual(removeBox?.x ?? 0);
    expect((removeBox?.x ?? 0) + (removeBox?.width ?? 0)).toBeLessThanOrEqual(width);
    await expect(picker).toHaveAttribute("title", /^Soja transgênica/);
    const text = picker.locator("span.truncate");
    expect(await text.evaluate((element) => element.scrollWidth > element.clientWidth)).toBe(true);
  });

  test("keep the custom period's Aplicar reachable on a short desktop screen", async ({ page }) => {
    test.skip(isPhone(page), "the phone opens the period in a sheet");
    await page.setViewportSize({ width: 1280, height: 720 });
    await open(page);

    const button = page.getByRole("button", { name: "Período: Últimos 7 dias" });
    await button.scrollIntoViewIfNeeded();
    await button.click();
    await page.getByRole("radio", { name: "Personalizado" }).click();
    await expect(page.getByRole("textbox", { name: "De", exact: true })).toBeFocused();

    const popover = page.locator("[data-slot='popover-content']");
    const box = await popover.boundingBox();
    expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(720);
    expect(box?.y ?? -1).toBeGreaterThanOrEqual(0);
    const apply = popover.getByRole("button", { name: "Aplicar" });
    await apply.scrollIntoViewIfNeeded();
    await expect(apply).toBeInViewport({ ratio: 1 });
  });
});
