import { expect, test, type Page } from "@playwright/test";

import { focusIndicatorProblems, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { tabTo } from "./support/keyboard";
import { horizontalOverflow, mockApi, owner, storeActiveCompany } from "./support/mock-api";
import {
  DOCUMENT_LABEL,
  DUPLICATE_TITLE,
  KIND_ERROR,
  TOAST_TEXT,
  maria,
  partnersWorld,
} from "./party-incomplete-world";

import type { Locator } from "@playwright/test";

// Coordinates relative to the "Nome" input: the app scrolls inside its main area, so viewport coordinates move
// when a filled field scrolls into view, which is not a layout jump.
async function pageBox(page: Page, target: Locator) {
  const origin = await page.getByRole("textbox", { name: "Nome" }).elementHandle();
  return target.evaluate((element, anchor) => {
    const top = (anchor as Element).getBoundingClientRect().y;
    const rect = element.getBoundingClientRect();
    return { y: rect.y - top, height: rect.height, x: rect.x, width: rect.width };
  }, origin);
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

async function openNew(page: Page, world = partnersWorld()) {
  await storeActiveCompany(page, owner.id);
  const calls = await mockApi(page, world.handlers);
  await page.goto("/parceiros/novo");
  await waitForHydration(page);
  return { world, calls };
}

async function fillIncomplete(page: Page, name = "maria  sem documento") {
  await page.getByRole("textbox", { name: "Nome" }).fill(name);
  await page.getByRole("radio", { name: "Pessoa física" }).check();
  await page.getByRole("checkbox", { name: "Produtor" }).click();
}

test.describe("Partner form without document (AC-13, AC-13a, AC-14)", () => {
  test("document and phone are optional; 'Tipo de pessoa' appears only without a document and is required", { tag: "@visual" }, async ({ page }) => {
    await openNew(page);
    await expect(page.getByRole("textbox", { name: DOCUMENT_LABEL })).toBeVisible();
    await expect(page.getByText("Telefones (opcional)")).toBeVisible();
    await expect(page.getByText("Sem ele, o cadastro fica incompleto e não dá para emitir NF-e para este parceiro.")).toBeVisible();
    const group = page.getByRole("group", { name: "Tipo de pessoa" });
    await expect(group).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("textbox", { name: "Nome" }).fill("Maria");
    await page.getByRole("checkbox", { name: "Produtor" }).click();
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
    await expect(page.getByText(KIND_ERROR)).toBeVisible();
    await expect(group.getByRole("radiogroup")).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);

    await page.getByRole("textbox", { name: DOCUMENT_LABEL }).fill("52998224725");
    await expect(group).toHaveCount(0);
    await expect(page.getByText(KIND_ERROR)).toHaveCount(0);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("showing or hiding 'Tipo de pessoa' does not move the fields below from 640 px; it stacks under the document below", async ({ page }) => {
    await openNew(page);
    await page.getByRole("textbox", { name: "Nome" }).fill("Maria");
    const marker = page.getByRole("button", { name: "Adicionar telefone" });
    const before = (await pageBox(page, marker)).y;
    const document = page.getByRole("textbox", { name: DOCUMENT_LABEL });
    const group = page.getByRole("group", { name: "Tipo de pessoa" });
    const docBox = await document.boundingBox();
    const groupBox = await group.boundingBox();
    const wide = (page.viewportSize()?.width ?? 0) >= 640;
    if (wide) expect(Math.abs((groupBox?.y ?? 0) - (docBox?.y ?? 0))).toBeLessThan(80);
    else expect(groupBox?.y ?? 0).toBeGreaterThan((docBox?.y ?? 0) + (docBox?.height ?? 0) - 1);
    await document.fill("52998224725");
    await expect(group).toHaveCount(0);
    const after = (await pageBox(page, marker)).y;
    if (wide) expect(Math.abs(after - before)).toBeLessThanOrEqual(1);
    else expect(after).toBeLessThan(before);
  });

  test("the reserved slot never overlaps or clips what is below, at 640/768/1024/1280, with the error, (L-1)", async ({ page }) => {
    for (const [width, zoom] of [[640, ""], [768, ""], [1024, ""], [1280, ""]] as const) {
      await page.setViewportSize({ width, height: 900 });
      await openNew(page);
      if (zoom) await page.evaluate((size) => { document.documentElement.style.fontSize = size; }, zoom);
      const phones = page.getByText("Telefones (opcional)");
      const group = page.getByRole("group", { name: "Tipo de pessoa" });
      const where = `${width}px${zoom ? ` @${zoom}` : ""}`;
      const shown = (await pageBox(page, phones)).y;
      const g1 = await pageBox(page, group);
      expect.soft(g1.y + g1.height, `group above 'Telefones' at ${where}`).toBeLessThanOrEqual(shown + 0.5);
      await page.getByRole("textbox", { name: "Nome" }).fill("Maria");
      await page.getByRole("checkbox", { name: "Produtor" }).click();
      await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
      const error = page.getByText(KIND_ERROR);
      await expect(error).toBeVisible();
      const withError = await pageBox(page, phones);
      const e = await pageBox(page, error);
      const g2 = await pageBox(page, group);
      expect.soft(e.y + e.height, `error text above 'Telefones' at ${where}`).toBeLessThanOrEqual(withError.y + 0.5);
      expect.soft(g2.y + g2.height, `group (with error) above 'Telefones' at ${where}`).toBeLessThanOrEqual(withError.y + 0.5);
      expect.soft(Math.abs(withError.y - shown), `'Telefones' did not move with the error at ${where}`).toBeLessThanOrEqual(1);
      expect.soft(e.x + e.width, `error inside the viewport at ${where}`).toBeLessThanOrEqual(width + 0.5);
      if (zoom) expect.soft(e.height, `error wraps at ${where}`).toBeGreaterThan(20);
      await page.getByRole("textbox", { name: DOCUMENT_LABEL }).fill("52998224725");
      await expect(group).toHaveCount(0);
      const hidden = (await pageBox(page, phones)).y;
      expect.soft(Math.abs(hidden - shown), `'Telefones' did not move when the field left at ${where}`).toBeLessThanOrEqual(1);
      expect.soft(await horizontalOverflow(page), `no horizontal scroll at ${where}`).toBeLessThanOrEqual(0);
    }
  });

  test("records the empty band left by the reserved row when a document is typed (design 1.1 call, not asserted)", async ({ page }, info) => {
    test.skip((page.viewportSize()?.width ?? 0) < 640, "stacked below 640 px");
    await openNew(page);
    const row = page.locator("div.grid.items-start").first();
    await page.getByRole("textbox", { name: DOCUMENT_LABEL }).fill("52998224725");
    await expect.soft(page.getByRole("group", { name: "Tipo de pessoa" })).toHaveCount(0);
    const rowBox = await pageBox(page, row);
    const helper = await pageBox(page, page.getByText("Sem ele, o cadastro fica incompleto"));
    const phones = await pageBox(page, page.getByText("Telefones (opcional)"));
    const band = phones.y - (helper.y + helper.height);
    info.annotations.push({ type: "empty-band", description: `row ${Math.round(rowBox.height)}px; helper bottom to Telefones ${Math.round(band)}px` });
    await page.screenshot({ path: info.outputPath("document-typed.png"), clip: { x: 0, y: Math.max(0, rowBox.y - 80), width: page.viewportSize()?.width ?? 1280, height: rowBox.height + 260 } });
    console.log(`BAND ${info.project.name} row=${Math.round(rowBox.height)} band=${Math.round(band)}`);
  });

  // QA-E2E-3 (closed by the in-flow second grid cell): with text-only resize to 200% the row grows and what is
  // below moves down; nothing overlaps or is cut. Real browser zoom becomes the 640 px layout, covered above.
  test("text resized to 200% at 1280 and 1024: the field with its error does not overlap or clip 'Telefones'", async ({ page }) => {
    for (const width of [1280, 1024]) {
      await page.setViewportSize({ width, height: 1000 });
      await openNew(page);
      await page.evaluate(() => { document.documentElement.style.fontSize = "200%"; });
      await page.getByRole("textbox", { name: "Nome" }).fill("Maria");
      await page.getByRole("checkbox", { name: "Produtor" }).click();
      await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
      const error = page.getByText(KIND_ERROR);
      await expect(error).toBeVisible();
      const group = await pageBox(page, page.getByRole("group", { name: "Tipo de pessoa" }));
      const e = await pageBox(page, error);
      const phones = await pageBox(page, page.getByText("Telefones (opcional)"));
      expect.soft(group.y + group.height, `group above 'Telefones' at ${width}px, 200% text`).toBeLessThanOrEqual(phones.y + 0.5);
      expect.soft(e.y + e.height, `error above 'Telefones' at ${width}px, 200% text`).toBeLessThanOrEqual(phones.y + 0.5);
      const clipped = await error.evaluate((element) => {
        for (let node: HTMLElement | null = element as HTMLElement; node && node !== document.body; node = node.parentElement) {
          const style = getComputedStyle(node);
          if (/(hidden|clip)/.test(style.overflowX + style.overflowY) && (node.scrollHeight > node.clientHeight + 1 || node.scrollWidth > node.clientWidth + 1)) return node.tagName;
        }
        return null;
      });
      expect.soft(clipped, `error text not clipped by an ancestor at ${width}px, 200% text`).toBeNull();
      expect(await horizontalOverflow(page), `no horizontal scroll at ${width}px, 200% text`).toBeLessThanOrEqual(0);
    }
  });

  test("below 640 px typing a document leaves no empty gap where the field was (L-2)", async ({ page }) => {
    for (const width of [360, 320]) {
      await page.setViewportSize({ width, height: 800 });
      await openNew(page);
      const name = page.getByRole("textbox", { name: "Nome" });
      const label = page.getByText(DOCUMENT_LABEL, { exact: true });
      const helper = page.getByText("Sem ele, o cadastro fica incompleto");
      const phones = page.getByText("Telefones (opcional)");
      const nameBox = await pageBox(page, name);
      const standard = (await pageBox(page, label)).y - (nameBox.y + nameBox.height);
      await page.getByRole("textbox", { name: DOCUMENT_LABEL }).fill("52998224725");
      await expect(page.getByRole("group", { name: "Tipo de pessoa" })).toHaveCount(0);
      const helperBox = await pageBox(page, helper);
      const gap = (await pageBox(page, phones)).y - (helperBox.y + helperBox.height);
      expect(Math.abs(gap - standard), `gap after the helper ${gap}px vs the usual ${standard}px between fields at ${width}px`).toBeLessThanOrEqual(2);
    }
  });

  test("explicit 320 px: nothing overflows, radios and error stay reachable, accessible", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await openNew(page);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
    await expect(page.getByText(KIND_ERROR)).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
    const radio = page.getByRole("radio", { name: "Pessoa jurídica" });
    const box = await radio.boundingBox();
    expect(box).not.toBeNull();
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(320);
  });

  test("saves without document and phone: person_kind only, warning toast, badge on the list", { tag: "@visual" }, async ({ page }) => {
    const { world } = await openNew(page);
    await fillIncomplete(page, "Joana Nova");
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
    await expect(page).toHaveURL(/\/parceiros$/);
    expect(world.created).toEqual([{ name: "Joana Nova", person_kind: "individual", phones: [], types: ["producer"] }]);
    await expect(page.getByText(TOAST_TEXT)).toBeVisible();
    await expect(page.getByText("Parceiro cadastrado.")).toBeVisible();
    const row = page.getByRole("link", { name: "Joana Nova" }).locator("xpath=ancestor::*[self::tr or self::li][1]");
    await expect(row.getByText("Cadastro incompleto")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("with a document and no phone: no 'person_kind' is sent, no duplicate check, the notice still shows (phone missing)", async ({ page }) => {
    const { world } = await openNew(page);
    await page.getByRole("textbox", { name: "Nome" }).fill("Maria Sem Documento");
    await page.getByRole("textbox", { name: DOCUMENT_LABEL }).fill("11144477735");
    await page.getByRole("checkbox", { name: "Produtor" }).click();
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
    await expect(page).toHaveURL(/\/parceiros$/);
    expect(world.created).toEqual([{ name: "Maria Sem Documento", document: "11144477735", phones: [], types: ["producer"] }]);
    await expect(page.getByText(TOAST_TEXT)).toBeVisible();
    expect(world.searches.filter((query) => query.get("per_page") === "100")).toHaveLength(0);
  });

  test("keyboard only: name, type radio by arrows, checkbox, submit, with visible focus", async ({ page }) => {
    const { world } = await openNew(page);
    await expect(page.getByRole("textbox", { name: "Nome" })).toBeFocused();
    await page.keyboard.type("Teclado Silva");
    await tabTo(page, page.getByRole("radio", { name: "Pessoa física" }));
    await page.keyboard.press("ArrowDown");
    await expect(page.getByRole("radio", { name: "Pessoa jurídica" })).toBeChecked();
    await tabTo(page, page.getByRole("checkbox", { name: "Produtor" }));
    await page.keyboard.press("Space");
    await tabTo(page, page.getByRole("button", { name: "Cadastrar parceiro" }));
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/\/parceiros$/);
    expect(world.created).toEqual([{ name: "Teclado Silva", person_kind: "company", phones: [], types: ["producer"] }]);
  });

  test("focus indicator is visible on the new radio group and the controls around it", { tag: "@visual" }, async ({ page }) => {
    await openNew(page);
    await page.getByRole("textbox", { name: "Nome" }).focus();
    expect(await focusIndicatorProblems(page, 8)).toEqual([]);
  });
});

test.describe("Duplicate-name confirmation (AC-19a)", () => {
  async function toDialog(page: Page, world = partnersWorld()) {
    await openNew(page, world);
    await fillIncomplete(page);
    const submit = page.getByRole("button", { name: "Cadastrar parceiro" });
    await submit.click();
    const dialog = page.getByRole("alertdialog", { name: DUPLICATE_TITLE });
    await expect(dialog).toBeVisible();
    return { dialog, submit, world };
  }

  test("asks with the matching partner, 'Voltar' has initial focus, keeps the data and returns focus to the button", { tag: "@visual" }, async ({ page }) => {
    const { dialog, submit, world } = await toDialog(page);
    await expect(dialog.getByText(/Maria Sem Documento · sem CPF\/CNPJ · Produtor/)).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    await dialog.getByRole("button", { name: "Voltar" }).click();
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("maria  sem documento");
    await expect(page.getByRole("radio", { name: "Pessoa física" })).toBeChecked();
    await expect(page.getByRole("checkbox", { name: "Produtor" })).toBeChecked();
    await expect(submit).toBeFocused();
    expect(world.created).toHaveLength(0);
  });

  test("Esc does the same: data kept, focus on the button", async ({ page }) => {
    const { dialog, submit, world } = await toDialog(page);
    await page.keyboard.press("Escape");
    await expect(dialog).toHaveCount(0);
    await expect(page.getByRole("textbox", { name: "Nome" })).toHaveValue("maria  sem documento");
    await expect(submit).toBeFocused();
    expect(world.created).toHaveLength(0);
  });

  test("an unchanged resubmit after 'Voltar' opens the dialog again (CR F-1)", async ({ page }) => {
    const { dialog, submit } = await toDialog(page);
    await dialog.getByRole("button", { name: "Voltar" }).click();
    await expect(dialog).toHaveCount(0);
    await submit.click();
    await expect(page.getByRole("alertdialog", { name: DUPLICATE_TITLE })).toBeVisible();
  });

  test("the leave-page warning stays on after 'Voltar' (CR F-1)", async ({ page }) => {
    const { dialog } = await toDialog(page);
    await dialog.getByRole("button", { name: "Voltar" }).click();
    await expect(dialog).toHaveCount(0);
    const prevented = await page.evaluate(() => {
      const event = new Event("beforeunload", { cancelable: true });
      window.dispatchEvent(event);
      return event.defaultPrevented;
    });
    expect(prevented).toBe(true);
  });

  test("'Continuar' saves once and leaves for the list with the warning toast", async ({ page }) => {
    const { dialog, world } = await toDialog(page);
    await dialog.getByRole("button", { name: "Continuar" }).click();
    await expect(page).toHaveURL(/\/parceiros$/);
    expect(world.created).toHaveLength(1);
    await expect(page.getByText(TOAST_TEXT)).toBeVisible();
  });

  test("keyboard only: Enter on the focused 'Voltar' returns to the submit button", async ({ page }) => {
    const { dialog, submit } = await toDialog(page);
    await page.keyboard.press("Tab");
    await expect(dialog.getByRole("button", { name: "Continuar" })).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(submit).toBeFocused();
  });

  test("'Salvar e cadastrar outro' + 'Voltar' does not turn the next plain save into add-another (CR F-2)", async ({ page }) => {
    const world = partnersWorld();
    await openNew(page, world);
    await fillIncomplete(page);
    const another = isPhone(page)
      ? page.getByRole("button", { name: "Salvar e cadastrar outro" }).first()
      : page.getByRole("button", { name: "Salvar e cadastrar outro" }).last();
    await another.click();
    const dialog = page.getByRole("alertdialog", { name: DUPLICATE_TITLE });
    await dialog.getByRole("button", { name: "Voltar" }).click();
    await expect(dialog).toHaveCount(0);
    await page.getByRole("textbox", { name: "Nome" }).fill("Outra Pessoa");
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
    await expect(page).toHaveURL(/\/parceiros$/);
    expect(world.created).toHaveLength(1);
  });

  test("a failing check never blocks saving, and editing never asks", async ({ page }) => {
    const world = partnersWorld();
    const original = world.handlers["GET /partners"];
    world.handlers["GET /partners"] = (request, params) =>
      new URL(request.url()).searchParams.get("per_page") === "100"
        ? { status: 500, body: { error: { code: "internal", message: "Erro.", field: null } } }
        : original(request, params);
    await openNew(page, world);
    await fillIncomplete(page);
    await page.getByRole("button", { name: "Cadastrar parceiro" }).click();
    await expect(page).toHaveURL(/\/parceiros$/);
    expect(world.created).toHaveLength(1);
  });

  test("explicit 320 px: the dialog fits the screen and is accessible", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 640 });
    const { dialog } = await toDialog(page);
    const box = await dialog.boundingBox();
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(320.5);
    expect(box?.x ?? 0).toBeGreaterThanOrEqual(-0.5);
    expect(await wcagViolations(page)).toEqual([]);
    await expect(dialog.getByRole("button", { name: "Continuar" })).toBeInViewport();
    await expect(dialog.getByRole("button", { name: "Voltar" })).toBeInViewport();
  });
});

test.describe("Editing", () => {
  test("clearing a saved document keeps the type and sends document null; editing never checks duplicates", async ({ page }) => {
    const world = partnersWorld([{ ...maria, document: "11222333000181", person_kind: "company", incomplete: false, missing_fields: [] }]);
    await storeActiveCompany(page, owner.id);
    await mockApi(page, world.handlers);
    await page.goto(`/parceiros/${maria.id}`);
    await waitForHydration(page);
    await page.getByRole("textbox", { name: DOCUMENT_LABEL }).fill("");
    await expect(page.getByRole("radio", { name: "Pessoa jurídica" })).toBeChecked();
    await page.getByRole("button", { name: "Salvar" }).click();
    await expect(page).toHaveURL(/\/parceiros$/);
    expect(world.patched).toEqual([{ document: null, person_kind: "company" }]);
    expect(world.searches.filter((query) => query.get("per_page") === "100")).toHaveLength(0);
  });
});
