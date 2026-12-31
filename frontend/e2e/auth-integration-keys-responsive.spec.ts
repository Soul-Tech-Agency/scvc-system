import { expect, test, type Locator, type Page } from "@playwright/test";

import { KEY_CATALOG, SCALE_KEY_SECRET } from "@/features/auth/test/integration-key-factories";
import { aMember, anIntegrationKey, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import {
  horizontalOverflow,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
} from "./support/mock-api";

const LONG_WITH_SPACES =
  "Automação da balança rodoviária da unidade de recebimento de grãos de Santa Luzia do Oeste Paulista";
const LONG_TOKEN =
  "Automacao-balanca-rodoviaria-unidade-recebimento-graos-Santa-Luzia-do-Oeste-Paulista-0123456789";

const scale = anIntegrationKey();
const reader = anIntegrationKey({
  id: "01960000-0000-7000-8000-0000000000f2",
  name: "Leitor do pátio",
  last_four: "9fk3",
  permissions: ["ticket:read"],
  created_at: "2026-10-02T15:00:00Z",
});

function handlers(keys = [scale, reader], extra: Handlers = {}): Handlers {
  return {
    ...signedIn(),
    "GET /permissions": () => ({ status: 200, body: { data: KEY_CATALOG } }),
    "GET /integration-keys": () => ({ status: 200, body: pageOf(keys) }),
    "GET /integration-keys/*": (_request, [id]) => ({
      status: 200,
      body: { data: keys.find((each) => each.id === id) ?? keys[0] },
    }),
    "POST /integration-keys": (request) => ({
      status: 201,
      body: {
        data: anIntegrationKey({ name: request.postDataJSON().name }),
        key: SCALE_KEY_SECRET,
      },
    }),
    ...extra,
  };
}

async function open(page: Page, path: string, keys = [scale, reader], extra: Handlers = {}) {
  await storeActiveCompany(page, owner.id);
  await mockApi(page, handlers(keys, extra));
  await page.goto(path);
  await waitForHydration(page);
}

const width = (page: Page) => page.viewportSize()?.width ?? 1280;
const height = (page: Page) => page.viewportSize()?.height ?? 720;
const isPhone = (page: Page) => width(page) < 768;

async function expectFits(page: Page) {
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  expect(await wcagViolations(page)).toEqual([]);
}

async function textFitsItsBox(locator: Locator) {
  return locator.evaluate((element) => element.scrollWidth <= element.clientWidth + 1);
}

async function createKey(page: Page, name: string) {
  await page.getByRole("textbox", { name: "Nome da chave" }).fill(name);
  await page.getByRole("checkbox", { name: "Criar Tickets" }).click();
  await page.getByRole("button", { name: "Criar chave" }).click();
  const dialog = page.getByRole("dialog", { name: "Chave criada" });
  await expect(dialog).toBeVisible();
  await waitForAnimations(page);
  return dialog;
}

test.describe("Chaves de integração: the list at every width", () => {
  test("uses list items on a phone and a table from 768 px", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/chaves-de-integracao");

    if (isPhone(page)) {
      await expect(page.getByRole("list", { name: "Chaves de integração" })).toBeVisible();
      await expect(page.getByRole("table")).toHaveCount(0);
      await expect(page.getByText("Final da chave ••••zA1b").first()).toBeVisible();
    } else {
      await expect(page.getByRole("table", { name: "Chaves de integração" })).toBeVisible();
      await expect(page.getByRole("columnheader")).toHaveText([
        "Nome",
        "Final da chave",
        "Permissões",
        "Criada em",
        "Ações",
      ]);
      await expect(page.getByRole("list", { name: "Chaves de integração" })).toHaveCount(0);
    }
    await expectFits(page);
  });

  test("puts Nova chave under the title at full width on a phone and keeps the targets at 44 px", async ({
    page,
  }) => {
    test.skip(!isPhone(page), "the full-width button and the 44 px targets are for a phone");
    await open(page, "/chaves-de-integracao");

    const create = await page.getByRole("link", { name: "Nova chave" }).boundingBox();
    const title = await page.getByRole("heading", { level: 1, name: "Chaves de integração" }).boundingBox();
    expect(create?.width).toBeGreaterThanOrEqual(width(page) - 40);
    expect((create?.y ?? 0) > (title?.y ?? 0)).toBe(true);
    const actions = await page.getByRole("button", { name: "Ações de Automação da balança" }).boundingBox();
    expect(actions?.width).toBeGreaterThanOrEqual(43.99);
    expect(actions?.height).toBeGreaterThanOrEqual(43.99);
  });

  test("keeps a long name with spaces inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/chaves-de-integracao", [anIntegrationKey({ name: LONG_WITH_SPACES })]);

    await expect(page.getByRole("link", { name: LONG_WITH_SPACES }).first()).toBeVisible();
    await expectFits(page);
  });

  test("keeps a long name without spaces inside the list", async ({ page }) => {
    await open(page, "/chaves-de-integracao", [anIntegrationKey({ name: LONG_TOKEN })]);

    const link = page.getByRole("link", { name: LONG_TOKEN }).first();
    await expect(link).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await textFitsItsBox(link)).toBe(true);
  });

  test("tells the owner which keys show salaries, inside the screen", { tag: "@visual" }, async ({ page }) => {
    const accountant = anIntegrationKey({
      id: "01960000-0000-7000-8000-0000000000f3",
      name: LONG_TOKEN,
      permissions: ["settlement:read", "transaction:read"],
    });
    await open(page, "/chaves-de-integracao", [scale, accountant], {
      "GET /members": () => ({
        status: 200,
        body: pageOf([aMember({ user_id: accountant.created_by, name: "Maria Souza" })]),
      }),
    });

    await expect(
      page.getByText(`${LONG_TOKEN}, criada por Maria Souza: Ver Lançamentos e Ver Baixas.`),
    ).toBeVisible();
    await expect(page.getByRole("link", { name: `Abrir a chave ${LONG_TOKEN}` })).toHaveAttribute(
      "href",
      `/chaves-de-integracao/${accountant.id}`,
    );
    await expectFits(page);
  });

  test("keeps the revoke confirmation of a long name inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/chaves-de-integracao", [anIntegrationKey({ name: LONG_WITH_SPACES })]);

    await page.getByRole("button", { name: `Ações de ${LONG_WITH_SPACES}` }).click();
    await page.getByRole("menuitem", { name: "Revogar" }).click();
    const dialog = page.getByRole("alertdialog", { name: `Revogar a chave ${LONG_WITH_SPACES}?` });
    await expect(dialog).toBeVisible();

    const box = await dialog.boundingBox();
    expect(box?.x).toBeGreaterThanOrEqual(0);
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(width(page));
    await expectFits(page);
  });
});

test.describe("Chaves de integração: a long name without spaces in the revoke confirmation", () => {
  test("keeps the title of the confirmation inside the dialog", async ({ page }) => {
    await open(page, "/chaves-de-integracao", [anIntegrationKey({ name: LONG_TOKEN })]);

    await page.getByRole("button", { name: `Ações de ${LONG_TOKEN}` }).click();
    await page.getByRole("menuitem", { name: "Revogar" }).click();
    const dialog = page.getByRole("alertdialog", { name: `Revogar a chave ${LONG_TOKEN}?` });
    await expect(dialog).toBeVisible();

    expect(await textFitsItsBox(dialog.getByRole("heading"))).toBe(true);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Chaves de integração: the form at every width", () => {
  test("shows the permissions as a table from 768 px and as blocks on a phone", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/chaves-de-integracao/nova");

    await expect(page.getByRole("checkbox", { name: "Criar Tickets" })).toBeVisible();
    if (isPhone(page)) {
      await expect(page.getByRole("table")).toHaveCount(0);
      await expect(page.getByRole("group", { name: "Tickets", exact: true })).toBeVisible();
    } else {
      await expect(page.getByRole("table")).toHaveCount(1);
      await expect(page.getByRole("group", { name: "Tickets", exact: true })).toHaveCount(0);
    }
    await expectFits(page);
  });

  test("keeps Cancelar and Criar chave in a sticky bar of 44 px buttons on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "the sticky bar is for a phone");
    await open(page, "/chaves-de-integracao/nova");

    const bar = page.locator('[data-slot="form-actions"]');
    await expect(bar).toBeVisible();
    expect(await bar.evaluate((element) => getComputedStyle(element).position)).toBe("sticky");
    const box = await bar.boundingBox();
    expect(Math.abs((box?.y ?? 0) + (box?.height ?? 0) - height(page))).toBeLessThanOrEqual(2);
    const cancel = await page.getByRole("button", { name: "Cancelar" }).boundingBox();
    const submit = await page.getByRole("button", { name: "Criar chave" }).boundingBox();
    expect(cancel?.height).toBeGreaterThanOrEqual(43.99);
    expect(submit?.height).toBeGreaterThanOrEqual(43.99);
    expect(Math.abs((cancel?.y ?? 0) - (submit?.y ?? 100))).toBeLessThanOrEqual(1);
  });

  test("right-aligns Cancelar and Criar chave from 768 px", async ({ page }) => {
    test.skip(isPhone(page), "a phone has the sticky bar");
    await open(page, "/chaves-de-integracao/nova");

    const submit = await page.getByRole("button", { name: "Criar chave" }).boundingBox();
    const field = await page.getByRole("textbox", { name: "Nome da chave" }).boundingBox();
    expect((submit?.x ?? 0) + (submit?.width ?? 0)).toBeGreaterThanOrEqual(
      (field?.x ?? 0) + (field?.width ?? 0) - 1,
    );
  });

  test("shows the result dialog inside the screen, with the whole key readable", { tag: "@visual" }, async ({ page }) => {
    await open(page, "/chaves-de-integracao/nova");

    const dialog = await createKey(page, "Automação da balança");

    const box = await dialog.boundingBox();
    expect(box?.x).toBeGreaterThanOrEqual(0);
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(width(page));
    expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual(height(page));
    const block = dialog.getByRole("textbox", { name: "Chave de integração" });
    const blockBox = await block.boundingBox();
    expect(blockBox?.height).toBeGreaterThanOrEqual(56);
    expect(await block.evaluate((element) => element.scrollHeight <= element.clientHeight + 1)).toBe(true);
    expect(await block.evaluate((element) => element.scrollWidth <= element.clientWidth + 1)).toBe(true);
    await expectFits(page);
  });

  test("opens the dialog from edge to edge at the bottom, with full-width 44 px buttons, on a phone", async ({ page }) => {
    test.skip(!isPhone(page), "the full-width dialog is for a phone");
    await open(page, "/chaves-de-integracao/nova");

    const dialog = await createKey(page, "Automação da balança");

    const box = await dialog.boundingBox();
    expect(Math.abs(box?.x ?? 16)).toBeLessThanOrEqual(1);
    expect(Math.abs(width(page) - (box?.width ?? 0))).toBeLessThanOrEqual(1);
    await expect
      .poll(async () => {
        const settled = await dialog.boundingBox();
        return Math.abs((page.viewportSize()?.height ?? 0) - ((settled?.y ?? 0) + (settled?.height ?? 0)));
      })
      .toBeLessThanOrEqual(1);
    for (const name of ["Copiar chave", "Concluir"]) {
      const button = await dialog.getByRole("button", { name }).boundingBox();
      expect(button?.height).toBeGreaterThanOrEqual(43.99);
      expect(button?.width).toBeGreaterThanOrEqual((box?.width ?? 0) - 50);
    }
    const saved = await dialog
      .getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" })
      .locator("xpath=ancestor::label")
      .boundingBox();
    expect(saved?.height).toBeGreaterThanOrEqual(43.99);
  });

  test("keeps the dialog at a readable width from 768 px", async ({ page }) => {
    test.skip(isPhone(page), "a phone has the full-width dialog");
    await open(page, "/chaves-de-integracao/nova");

    const dialog = await createKey(page, "Automação da balança");

    const box = await dialog.boundingBox();
    expect(box?.width).toBeLessThanOrEqual(513);
    const copy = await dialog.getByRole("button", { name: "Copiar chave" }).boundingBox();
    expect(copy?.width).toBeLessThan((box?.width ?? 0) / 2);
  });

  test("keeps a long name without spaces inside the result dialog", async ({ page }) => {
    await open(page, "/chaves-de-integracao/nova");

    const dialog = await createKey(page, LONG_TOKEN);

    expect(await textFitsItsBox(dialog.getByText(LONG_TOKEN, { exact: true }))).toBe(true);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});

test.describe("Chaves de integração: one key at every width", () => {
  test("puts Revogar chave at full width on a phone and keeps the form inside the screen", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/chaves-de-integracao/${scale.id}`);

    const revoke = page.getByRole("button", { name: "Revogar chave" });
    await expect(revoke).toBeVisible();
    if (isPhone(page)) {
      const box = await revoke.boundingBox();
      expect(box?.width).toBeGreaterThanOrEqual(width(page) - 40);
      expect(box?.height).toBeGreaterThanOrEqual(43.99);
    }
    await expectFits(page);
  });

  test("keeps a long name with spaces inside the screen, in the title and in the form", { tag: "@visual" }, async ({ page }) => {
    const long = anIntegrationKey({ name: LONG_WITH_SPACES });
    await open(page, `/chaves-de-integracao/${long.id}`, [long]);

    await expect(page.getByRole("heading", { level: 1, name: LONG_WITH_SPACES })).toBeVisible();
    await expectFits(page);
  });

  test("keeps a long name without spaces inside the title", async ({ page }) => {
    const long = anIntegrationKey({ name: LONG_TOKEN });
    await open(page, `/chaves-de-integracao/${long.id}`, [long]);

    const title = page.getByRole("heading", { level: 1, name: LONG_TOKEN });
    await expect(title).toBeVisible();
    expect(await textFitsItsBox(title)).toBe(true);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });

  test("keeps the read-only view inside the screen", { tag: "@visual" }, async ({ page }) => {
    await storeActiveCompany(page, "c7");
    await mockApi(page, {
      ...handlers(),
      ...signedIn({
        companies: [
          {
            ...owner,
            id: "c7",
            name: "Cerealista Leitura",
            membership: { member_id: "m9", role: "restricted", permissions: ["integration_key:read"], effective_permissions: ["integration_key:read"] },
          },
        ],
      }),
    });
    await page.goto(`/chaves-de-integracao/${scale.id}`);
    await waitForHydration(page);

    await expect(page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
    await expect(page.getByText("Tickets: Ver, Criar")).toBeVisible();
    await expectFits(page);
  });
});
