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
  test("document and phone are optional; 'Tipo de pessoa' appears only without a document and is required", async ({ page }) => {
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
    // Finding QA-E2E-1 (F1, design 1.1): the row grows with "Tipo de pessoa" (about 43 px with its error, 29 px without
    // the CPF/CNPJ helper wrapped) so the phones block jumps. Expected-fail until F1 fixes it; remove this line then.
    test.fail((page.viewportSize()?.width ?? 0) >= 640, "QA-E2E-1: layout jump when 'Tipo de pessoa' appears/disappears");
    await openNew(page);
    const marker = page.getByRole("button", { name: "Adicionar telefone" });
    const before = (await marker.boundingBox())?.y ?? 0;
    const document = page.getByRole("textbox", { name: DOCUMENT_LABEL });
    const group = page.getByRole("group", { name: "Tipo de pessoa" });
    const docBox = await document.boundingBox();
    const groupBox = await group.boundingBox();
    const wide = (page.viewportSize()?.width ?? 0) >= 640;
    if (wide) expect(Math.abs((groupBox?.y ?? 0) - (docBox?.y ?? 0))).toBeLessThan(80);
    else expect(groupBox?.y ?? 0).toBeGreaterThan((docBox?.y ?? 0) + (docBox?.height ?? 0) - 1);
    await document.fill("52998224725");
    await expect(group).toHaveCount(0);
    const after = (await marker.boundingBox())?.y ?? 0;
    if (wide) expect(Math.abs(after - before)).toBeLessThanOrEqual(1);
    else expect(after).toBeLessThan(before);
  });

  test("explicit 320 px: nothing overflows, radios and error stay reachable, accessible", async ({ page }) => {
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

  test("saves without document and phone: person_kind only, warning toast, badge on the list", async ({ page }) => {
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

  test("focus indicator is visible on the new radio group and the controls around it", async ({ page }) => {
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

  test("asks with the matching partner, 'Voltar' has initial focus, keeps the data and returns focus to the button", async ({ page }) => {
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

  test("explicit 320 px: the dialog fits the screen and is accessible", async ({ page }) => {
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
