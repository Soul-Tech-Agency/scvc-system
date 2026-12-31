import { expect, test, type Page } from "@playwright/test";

import { aCompany, aPartner, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { skipToContent, tabTo } from "./support/keyboard";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const linkedFarm = aCompany({
  id: "f1",
  name: "Fazenda Santa Luzia",
  kind: "farm",
  document: "52998224725",
});
const openFarm = aCompany({
  id: "f2",
  name: "Sítio Santa Rita",
  kind: "farm",
  document: "11144477735",
});
const ownFarm = aCompany({ id: "f3", name: "Fazenda Própria", kind: "farm", document: "39053344705" });
const restrictedMerchant = aCompany({
  membership: { member_id: "m9", role: "restricted", permissions: [], effective_permissions: [] },
});
const restrictedFarm = aCompany({
  ...ownFarm,
  membership: { member_id: "m8", role: "restricted", permissions: [], effective_permissions: [] },
});
const partnerOfOpenFarm = aPartner({ id: "p2", name: "Sítio Santa Rita (cadastro)", document: "11144477735" });

function aLink(overrides: Record<string, unknown> = {}) {
  return {
    id: "l1",
    farm: { id: linkedFarm.id, name: linkedFarm.name },
    grain_merchant: { id: owner.id, name: owner.name },
    partner: { id: "p1", name: "Fazenda Santa Luzia (cadastro)" },
    partner_removed: false,
    created_at: "2026-10-27T13:00:00Z",
    ...overrides,
  };
}

async function world(
  page: Page,
  { active = owner, companies = [owner, linkedFarm, openFarm], links = [aLink()] as ReturnType<typeof aLink>[] } = {},
) {
  let current = [...links];
  const state = { posted: [] as unknown[], deleted: [] as string[] };
  await storeActiveCompany(page, active.id);
  await mockApi(page, {
    ...signedIn({ companies: [active, ...companies.filter((company) => company.id !== active.id)] }),
    "GET /company-links": () => ({ status: 200, body: pageOf(current) }),
    "POST /company-links": (request) => {
      state.posted.push(request.postDataJSON());
      const created = aLink({
        id: "l2",
        farm: { id: openFarm.id, name: openFarm.name },
        partner: { id: partnerOfOpenFarm.id, name: partnerOfOpenFarm.name },
      });
      current = [...current, created];
      return { status: 201, body: { data: created } };
    },
    "DELETE /company-links/*": (_request, [id]) => {
      state.deleted.push(id);
      const removed = current.find((link) => link.id === id);
      current = current.filter((link) => link.id !== id);
      return { status: 200, body: { data: removed } };
    },
    "GET /partners": () => ({ status: 200, body: pageOf([partnerOfOpenFarm]) }),
    "GET /partners/*": () => ({ status: 200, body: { data: partnerOfOpenFarm } }),
  });
  await page.goto("/companhia");
  return state;
}

const section = (page: Page, name: string) => page.getByRole("region", { name });

test.describe("Vínculos entre companhias", () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 900 });
  });

  test("a cerealista owner links a farm with the keyboard and the focus lands on the new row", { tag: "@visual" }, async ({ page }) => {
    // Long keyboard flow (plus axe scans): needs more than the default 30s when the machine is busy.
    test.slow();
    const state = await world(page);
    const links = section(page, "Fazendas vinculadas");
    const table = links.getByRole("table", { name: "Fazendas vinculadas" });
    // The table only shows after the route and its queries load, which is slow when the machine is busy.
    await expect(table.getByRole("row")).toHaveCount(2, { timeout: 15_000 });
    await expect(table.getByRole("link", { name: "Fazenda Santa Luzia (cadastro)" })).toHaveAttribute(
      "href",
      "/parceiros/p1",
    );
    await expect(table.getByRole("cell", { name: "27/10/2026" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    const open = links.getByRole("button", { name: "Vincular fazenda" });
    await skipToContent(page);
    await tabTo(page, open);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Vincular fazenda" });
    await expect(dialog.getByRole("combobox", { name: "Fazenda", exact: true })).toContainText("Sítio Santa Rita");
    await expect(dialog.getByRole("combobox", { name: "Cadastro da fazenda nesta cerealista" })).toContainText(
      partnerOfOpenFarm.name,
    );
    expect(await wcagViolations(page)).toEqual([]);

    await dialog.getByRole("combobox", { name: "Fazenda", exact: true }).focus();
    await page.keyboard.press("Enter");
    const disabled = page.getByRole("option", { name: /Fazenda Santa Luzia.*Já vinculada/ });
    await expect(disabled).toHaveAttribute("aria-disabled", "true");
    await page.keyboard.press("Escape");
    await expect(dialog).toBeVisible();

    await tabTo(page, dialog.getByRole("button", { name: "Vincular fazenda" }));
    await page.keyboard.press("Enter");
    // The dialog closes only after the POST round trip plus its exit animation: slow when the machine is busy.
    // The toast lives about 4 s, so it is awaited together with the dialog, not after it.
    await Promise.all([
      expect(dialog).toBeHidden({ timeout: 15_000 }),
      expect(page.getByText("Fazenda vinculada.")).toBeVisible({ timeout: 15_000 }),
    ]);
    expect(state.posted).toEqual([{ farm_company_id: openFarm.id, partner_id: partnerOfOpenFarm.id }]);
    await expect(table.getByText("Sítio Santa Rita", { exact: true })).toBeFocused();
  });

  test("cancelling the link returns the focus to its button", async ({ page }) => {
    // Skip link plus a dialog round trip: needs more than the default 30s when the machine is busy.
    test.slow();
    await world(page);
    const open = section(page, "Fazendas vinculadas").getByRole("button", { name: "Vincular fazenda" });
    await skipToContent(page);
    await tabTo(page, open);
    await page.keyboard.press("Enter");
    const dialog = page.getByRole("dialog", { name: "Vincular fazenda" });
    await expect(dialog.getByRole("combobox", { name: "Fazenda", exact: true })).toContainText("Sítio Santa Rita", {
      timeout: 15_000,
    });
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
    await expect(open).toBeFocused();

    await page.keyboard.press("Enter");
    await tabTo(page, dialog.getByRole("button", { name: "Cancelar" }));
    await page.keyboard.press("Enter");
    await expect(dialog).toBeHidden();
    await expect(open).toBeFocused();
  });

  test("cancelling the removal returns the focus to its button", async ({ page }) => {
    test.slow();
    await world(page);
    const remove = section(page, "Fazendas vinculadas").getByRole("button", {
      name: "Desfazer o vínculo com Fazenda Santa Luzia",
    });
    await skipToContent(page);
    await tabTo(page, remove);
    await page.keyboard.press("Enter");
    const confirm = page.getByRole("alertdialog");
    await expect(confirm.getByRole("button", { name: "Cancelar" })).toBeFocused();
    await page.keyboard.press("Enter");
    await expect(confirm).toBeHidden();
    await expect(remove).toBeFocused();
  });

  test("a cerealista owner removes a link and the focus goes to the heading", { tag: "@visual" }, async ({ page }) => {
    const state = await world(page);
    const links = section(page, "Fazendas vinculadas");
    await links.getByRole("button", { name: "Desfazer o vínculo com Fazenda Santa Luzia" }).click();
    const confirm = page.getByRole("alertdialog", { name: "Desfazer o vínculo com Fazenda Santa Luzia?" });
    await expect(confirm).toContainText("deixa de ver o saldo, os tickets e as saídas dela nesta cerealista.");
    expect(await wcagViolations(page)).toEqual([]);
    await confirm.getByRole("button", { name: "Desfazer vínculo" }).click();
    await expect(confirm).toBeHidden();
    await expect(page.getByText("Vínculo desfeito.")).toBeVisible();
    expect(state.deleted).toEqual(["l1"]);
    await expect(links.getByText("Nenhuma fazenda vinculada.")).toBeVisible();
    await expect(links.getByRole("heading", { name: "Fazendas vinculadas" })).toBeFocused();
  });

  test("a restricted member of the cerealista sees no record column and no actions", async ({ page }) => {
    await world(page, { active: restrictedMerchant, links: [aLink({ partner: null })] });
    const links = section(page, "Fazendas vinculadas");
    await expect(links.getByRole("columnheader")).toHaveText(["Fazenda", "Desde"]);
    await expect(links.getByRole("button")).toHaveCount(0);
  });

  test("a farm owner sees the cerealista by name only and may remove", async ({ page }) => {
    await world(page, {
      active: ownFarm,
      companies: [owner],
      links: [aLink({ farm: { id: ownFarm.id, name: ownFarm.name }, partner: null, partner_removed: true })],
    });
    const links = section(page, "Cerealistas vinculadas");
    await expect(links.getByRole("columnheader")).toHaveText(["Cerealista", "Desde", "Ações"]);
    await expect(links.getByText("Cadastro removido")).toBeVisible();
    await expect(links.getByRole("link")).toHaveCount(0);
    await expect(links.getByRole("button", { name: "Vincular fazenda" })).toHaveCount(0);
    await links.getByRole("button", { name: `Desfazer o vínculo com ${owner.name}` }).click();
    await expect(page.getByRole("alertdialog")).toContainText(
      `Esta fazenda deixa de ver o saldo, os tickets e as saídas dela na ${owner.name}. Os tickets já escolhidos em colheitas continuam na fazenda. Para vincular de novo, peça ao dono da cerealista.`,
    );
  });

  test("a restricted farm member sees the empty state without actions", async ({ page }) => {
    await world(page, { active: restrictedFarm, companies: [owner], links: [] });
    const links = section(page, "Cerealistas vinculadas");
    await expect(links.getByText("Nenhuma cerealista vinculada.")).toBeVisible();
    await expect(links.getByRole("button")).toHaveCount(0);
  });

  test("is accessible in dark mode", { tag: "@visual" }, async ({ page }, testInfo) => {
    test.skip(testInfo.project.name !== "desktop", "one run is enough");
    await page.emulateMedia({ colorScheme: "dark" });
    await world(page, { links: [aLink({ partner_removed: true })] });
    await expect(section(page, "Fazendas vinculadas").getByText("Cadastro removido")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    await section(page, "Fazendas vinculadas").getByRole("button", { name: "Vincular fazenda" }).click();
    await expect(page.getByRole("dialog").getByRole("combobox", { name: "Fazenda", exact: true })).toContainText("Sítio Santa Rita");
    expect(await wcagViolations(page)).toEqual([]);
  });

  for (const width of [360, 768, 1280]) {
    test(`fits ${width} px and draws ${width < 768 ? "blocks" : "the table"}`, { tag: "@visual" }, async ({ page }, testInfo) => {
      test.skip(testInfo.project.name !== "desktop", "the widths are set here");
      await page.setViewportSize({ width, height: 900 });
      await world(page);
      const links = section(page, "Fazendas vinculadas");
      await expect(links.getByText("Fazenda Santa Luzia", { exact: true })).toBeVisible();
      await expect(links.getByRole("table")).toHaveCount(width < 768 ? 0 : 1);
      if (width < 768) {
        await expect(links.getByText("Desde 27/10/2026")).toBeVisible();
        const remove = links.getByRole("button", { name: "Desfazer o vínculo com Fazenda Santa Luzia" });
        expect((await remove.boundingBox())?.height).toBeGreaterThanOrEqual(43.99);
      }
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
      await links.getByRole("button", { name: "Vincular fazenda" }).click();
      const dialog = page.getByRole("dialog", { name: "Vincular fazenda" });
      await expect(dialog.getByRole("combobox", { name: "Fazenda", exact: true })).toContainText("Sítio Santa Rita");
      expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
      expect(await wcagViolations(page)).toEqual([]);
    });
  }
});
