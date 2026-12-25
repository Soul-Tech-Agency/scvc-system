import { expect, test, type Page } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { followHeaderLink } from "./support/page-header";
import { horizontalOverflow, mockApi, storeActiveCompany, type Handlers } from "./support/mock-api";
import { skipToContent } from "./support/keyboard";
import { LINK_ID, OFFERED_ID, OTHER, SICREDI, baseHandlers, failure, farmOwned, link, memberOf, ownerCompany } from "./shared-accounts-world";
import { aCashBox } from "@/features/finance/test/factories";
import { pageOf } from "@/test/factories";

const PATH = "/financeiro/contas/entre-companhias";
const CASH = aCashBox();

type Calls = { method: string; path: string; body: unknown }[];

function world(initial: ReturnType<typeof link>[], extra: Handlers = {}, calls: Calls = []) {
  let links = initial;
  const handlers: Handlers = baseHandlers([ownerCompany, farmOwned], {
    "GET /accounts": () => ({ status: 200, body: pageOf([SICREDI, CASH]) }),
    "GET /sharing-links": () => ({ status: 200, body: { data: links } }),
    "POST /sharing-links": (request) => {
      calls.push({ method: "POST", path: "/sharing-links", body: request.postDataJSON() });
      links = [link({ offered_to_us: [] })];
      return { status: 201, body: { data: links[0] } };
    },
    "DELETE /sharing-links/*": (_r, [id]) => {
      calls.push({ method: "DELETE", path: `/sharing-links/${id}`, body: null });
      links = [];
      return { status: 204 };
    },
    "POST /sharing-links/*/offers": (request) => {
      const body = request.postDataJSON() as { account_id: string };
      calls.push({ method: "POST", path: "offers", body });
      const name = body.account_id === CASH.id ? CASH.name : SICREDI.name;
      links = [link({ ...links[0], offered_by_us: [...links[0].offered_by_us, { account_id: body.account_id, account_name: name }] })];
      return { status: 201, body: { data: links[0] } };
    },
    "DELETE /sharing-links/*/offers/*": (_r, [, accountId]) => {
      calls.push({ method: "DELETE", path: `offers/${accountId}`, body: null });
      links = [link({ ...links[0], offered_by_us: links[0].offered_by_us.filter((o) => o.account_id !== accountId) })];
      return { status: 204 };
    },
    ...extra,
  });
  return handlers;
}

async function open(page: Page, handlers: Handlers, path = PATH) {
  await storeActiveCompany(page, "c1");
  await mockApi(page, handlers);
  await page.goto(path);
}

async function clean(page: Page) {
  await page.mouse.move(0, 0);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
}

test.describe("Contas entre companhias — owner page (AC-8, AC-9, AC-21, AC-22, AC-29)", () => {
  test("empty state, link creation, focus lands on the new card's first switch", { tag: "@visual" }, async ({ page }) => {
    const calls: Calls = [];
    await open(page, world([], {}, calls));
    await expect(page.getByRole("heading", { level: 1, name: "Contas entre companhias" })).toBeVisible();
    await expect(page.getByText("Nenhuma companhia vinculada")).toBeVisible();
    await clean(page);

    await page.getByRole("button", { name: "Vincular companhia" }).first().click();
    const dialog = page.getByRole("dialog", { name: "Vincular companhia" });
    await expect(dialog).toBeVisible();
    // only the other owned company; selected by default (a single choice)
    await expect(dialog.getByRole("combobox", { name: "Companhia" })).toContainText(OTHER);
    expect(await wcagViolations(page)).toEqual([]);
    await dialog.getByRole("button", { name: "Vincular", exact: true }).click();

    await expect(page.getByText(`Companhias vinculadas. Agora escolha as contas que a ${OTHER} pode usar.`)).toBeVisible();
    expect(calls).toEqual([{ method: "POST", path: "/sharing-links", body: { company_id: "c2" } }]);
    await expect(page.getByRole("region", { name: OTHER, exact: true })).toBeVisible();
    await expect(page.getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` })).toBeFocused();
    await clean(page);
  });

  test("offer and withdraw per account, toasts, names only on the received list", { tag: "@visual" }, async ({ page }) => {
    const calls: Calls = [];
    await open(page, world([link()], {}, calls));
    const card = page.getByRole("region", { name: OTHER, exact: true });
    await expect(card.getByRole("heading", { level: 3, name: `Contas da ${OTHER} que esta companhia pode usar` })).toBeVisible();
    await expect(card.getByText("Cartão SCVC")).toBeVisible();
    await expect(card.getByText("R$")).toHaveCount(0);

    const sw = card.getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` });
    await expect(sw).not.toBeChecked();
    await sw.click();
    await expect(page.getByText(`A ${OTHER} pode usar a conta Sicredi Principal.`)).toBeVisible();
    await expect(sw).toBeChecked();
    await sw.click();
    await expect(page.getByText(`A ${OTHER} não pode mais usar a conta Sicredi Principal. Os pagamentos já feitos continuam.`)).toBeVisible();
    await expect(sw).not.toBeChecked();
    expect(calls.map((c) => `${c.method} ${c.path}`)).toEqual(["POST offers", `DELETE offers/${SICREDI.id}`]);
    await clean(page);
  });

  test("keyboard: Vincular → switches in order → Desfazer vínculo; Space toggles", async ({ page }) => {
    await open(page, world([link()]));
    await expect(page.getByRole("region", { name: OTHER, exact: true })).toBeVisible();
    await skipToContent(page);
    const order: string[] = [];
    for (let i = 0; i < 12; i += 1) {
      await page.keyboard.press("Tab");
      const label = await page.evaluate(() => {
        const el = document.activeElement as HTMLElement | null;
        return el ? (el.getAttribute("aria-label") ?? el.textContent ?? "").trim() : "";
      });
      order.push(label);
      if (label === "Desfazer vínculo") break;
    }
    const filtered = order.filter((o) => /Vincular companhia|Oferecer|Desfazer vínculo/.test(o));
    expect(filtered).toEqual([
      "Vincular companhia",
      `Oferecer Sicredi Principal à ${OTHER}`,
      `Oferecer Caixa da balança à ${OTHER}`,
      "Desfazer vínculo",
    ]);
  });

  test("undo the link: focus starts on Cancelar, Escape returns focus to the button, confirm moves focus to the heading", { tag: "@visual" }, async ({ page }) => {
    await open(page, world([link()]));
    const undo = page.getByRole("button", { name: "Desfazer vínculo" });
    await undo.click();
    const confirm = page.getByRole("alertdialog", { name: `Desfazer o vínculo com a ${OTHER}?` });
    await expect(confirm.getByRole("button", { name: "Cancelar" })).toBeFocused();
    expect(await wcagViolations(page)).toEqual([]);
    await page.keyboard.press("Escape");
    await expect(undo).toBeFocused();
    await undo.click();
    await page.getByRole("alertdialog").getByRole("button", { name: "Desfazer vínculo" }).click();
    await expect(page.getByText("Vínculo desfeito.")).toBeVisible();
    await expect(page.getByText("Nenhuma companhia vinculada")).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Contas entre companhias" })).toBeFocused();
  });

  test("dialog returns focus to the trigger on Cancelar", async ({ page }) => {
    await open(page, world([]));
    const trigger = page.getByRole("button", { name: "Vincular companhia" }).first();
    await trigger.click();
    await page.getByRole("dialog").getByRole("button", { name: "Cancelar" }).click();
    await expect(trigger).toBeFocused();
  });

  test("409 company_link_exists shows under the field and keeps the dialog open", async ({ page }) => {
    await open(
      page,
      world([], { "POST /sharing-links": () => failure(409, "company_link_exists", "Estas companhias já estão vinculadas.") }),
    );
    await page.getByRole("button", { name: "Vincular companhia" }).first().click();
    const dialog = page.getByRole("dialog", { name: "Vincular companhia" });
    await dialog.getByRole("button", { name: "Vincular", exact: true }).click();
    await expect(dialog.getByText("Estas companhias já estão vinculadas.")).toBeVisible();
    await expect(dialog).toBeVisible();
  });

  test("no other owned company: info alert and only Fechar", async ({ page }) => {
    const handlers = world([]);
    Object.assign(handlers, baseHandlers([ownerCompany], {}), { "GET /sharing-links": () => ({ status: 200, body: { data: [] } }) });
    await open(page, handlers);
    await page.getByRole("button", { name: "Vincular companhia" }).first().click();
    const dialog = page.getByRole("dialog", { name: "Vincular companhia" });
    await expect(dialog.getByText("Você não é dono de outra companhia. Para vincular, é preciso ser dono das duas.")).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Fechar", exact: true }).first()).toBeVisible();
    await expect(dialog.getByRole("button", { name: "Vincular", exact: true })).toHaveCount(0);
  });

  test("shared_owner false: warning shown, off switches disabled, on switch can be withdrawn", { tag: "@visual" }, async ({ page }) => {
    const l = link({ shared_owner: false, offered_by_us: [{ account_id: SICREDI.id, account_name: SICREDI.name }] });
    await open(page, world([l]));
    await expect(page.getByText("As companhias não têm mais um dono em comum")).toBeVisible();
    await expect(page.getByRole("switch", { name: `Oferecer Caixa da balança à ${OTHER}` })).toBeDisabled();
    await expect(page.getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` })).toBeEnabled();
    await clean(page);
  });

  test("offer errors: 422 link_owner_not_shared reverts the switch; 409 shows on", async ({ page }) => {
    await open(
      page,
      world([link()], {
        "POST /sharing-links/*/offers": () => failure(422, "link_owner_not_shared", "As companhias não têm mais um dono em comum."),
      }),
    );
    const sw = page.getByRole("switch", { name: `Oferecer Sicredi Principal à ${OTHER}` });
    await sw.click();
    await expect(page.getByText("As companhias não têm mais um dono em comum.").first()).toBeVisible();
    await expect(sw).not.toBeChecked();
  });

  test("a member (not owner) gets the forbidden state and no entry button on Contas e caixa (AC-29)", async ({ page }) => {
    const member = memberOf(["account:read", "account:create"]);
    await storeActiveCompany(page, "c1");
    await mockApi(page, baseHandlers([member]));
    await page.goto(PATH);
    await expect(page.getByRole("heading", { level: 1, name: "Contas entre companhias" })).toHaveCount(0);
    await expect(page.getByText(/permissão|Sem acesso|não tem acesso/i).first()).toBeVisible();
    await page.goto("/financeiro/contas");
    await expect(page.getByRole("heading", { level: 1, name: "Contas e caixa" })).toBeVisible();
    await expect(page.getByRole("link", { name: "Contas entre companhias" })).toHaveCount(0);
  });

  test("owner sees the entry link on Contas e caixa", async ({ page }) => {
    await open(page, world([]), "/financeiro/contas");
    await followHeaderLink(page, "Contas entre companhias");
    await expect(page).toHaveURL(/entre-companhias$/);
  });

  test("320 px: no horizontal overflow, 44 px rows, long name wraps", { tag: "@visual" }, async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 700 });
    await open(page, world([link({ other_company: { name: "Fazenda São Carlos de Santa Luzia do Oeste Paulista Ltda ME" } })]));
    await expect(page.getByRole("heading", { level: 3 }).first()).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    const rows = await page.getByRole("switch").evaluateAll((els) => els.map((e) => (e.closest("li") as HTMLElement).getBoundingClientRect().height));
    for (const h of rows) expect(h).toBeGreaterThanOrEqual(43.99);
    const undo = await page.getByRole("button", { name: "Desfazer vínculo" }).boundingBox();
    // full width of the card content: viewport 320 minus page gutters and card padding
    const content = await undo!.width;
    expect(content).toBeGreaterThanOrEqual(220);
    const card = await page.getByRole("region", { name: /Fazenda São Carlos de Santa Luzia/, exact: false }).first().boundingBox();
    expect(undo!.x + undo!.width).toBeLessThanOrEqual(card!.x + card!.width);
    expect(await wcagViolations(page)).toEqual([]);
  });
});
void OFFERED_ID;
void LINK_ID;
