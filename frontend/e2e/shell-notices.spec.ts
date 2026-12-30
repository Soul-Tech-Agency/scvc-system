import { expect, test, type Page } from "@playwright/test";

import { aFiscalProfile } from "@/features/fiscal/test/factories";

import { waitForAnimations } from "./support/axe";
import { owner, type Handlers } from "./support/mock-api";
import { openNotices } from "./support/notices";
import { expectAccessible, isPhone, openAs, weighing } from "./weighing-mock";

const certificate = (expiresAt: string): Handlers => ({
  "GET /fiscal-profile": () => ({
    status: 200,
    body: { data: aFiscalProfile({ certificate: { owner: "BOA SAFRA LTDA:11222333000181", expires_at: expiresAt } }) },
  }),
});

const everyNotice = (): Handlers => ({
  ...weighing(),
  ...certificate("2020-01-10T12:00:00Z"),
  "GET /scale-reviews/summary": () => ({
    status: 200,
    body: { data: { can_decide: true, removals: 3, changes: 1, reasons_pending: 2, months_closed: 3, awaiting_links: 12, rejected: 3 } },
  }),
});

const bellOf = (page: Page) => page.getByRole("banner").getByRole("button", { name: /^Avisos/ });

test.describe("the bell of the header", () => {
  test("lists every notice in a card of its category and puts no band above the page", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets", everyNotice());
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 6");
    await expect(page.getByText("Exclusões e alterações para revisar")).toHaveCount(0);
    await expectAccessible(page);

    const notices = await openNotices(page, 6);

    await expect(notices.getByRole("listitem")).toHaveCount(6);
    await expect(notices).toContainText("Venceu em 10/01/2020. A companhia não pode emitir notas fiscais.");
    await expect(notices).toContainText("3 exclusões e 1 alteração");
    await expect(notices).toContainText("2 tickets esperam o motivo");
    await expect(notices).toContainText("Ainda não entraram no estoque");
    await expect(notices).toContainText("Precisam de correção");
    await expect(notices).toContainText("3 tickets entram sozinhos depois");
    await waitForAnimations(page);
    await expectAccessible(page);
    if (isPhone(page)) {
      const targets = [
        ...(await notices.getByRole("listitem").all()),
        ...(await notices.getByRole("group", { name: "Filtrar por categoria" }).getByRole("button").all()),
        notices.getByRole("link", { name: "Vincular códigos" }),
      ];
      for (const target of targets) {
        expect((await target.boundingBox())?.height ?? 0).toBeGreaterThanOrEqual(43.99);
      }
    }
  });

  test("works with an API of the version before, that does not count the tickets yet", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(error.message));
    page.on("console", (message) => {
      const isMockWithoutRoute = message.text().includes("status of 404");
      if (message.type() === "error" && !isMockWithoutRoute) errors.push(message.text());
    });
    await openAs(page, "/balanca/tickets", {
      ...weighing(),
      "GET /scale-reviews/summary": () => ({
        status: 200,
        body: { data: { can_decide: true, removals: 1, changes: 0, reasons_pending: 0 } },
      }),
    });

    const notices = await openNotices(page, 1);

    await expect(notices.getByRole("listitem")).toHaveCount(1);
    await expect(notices).toContainText("1 exclusão");
    await expect(page.locator("body")).not.toContainText(/NaN|undefined|Não foi possível/);
    expect(errors).toEqual([]);
  });

  test("says that there is no notice, with no number", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets");
    await expect(bellOf(page)).toHaveAccessibleName("Avisos");
    await expect(bellOf(page)).toHaveText("");

    const notices = await openNotices(page, 0);

    await expect(notices.getByText("Nenhum aviso.")).toBeVisible();
    await waitForAnimations(page);
    await expectAccessible(page);
  });

  test("keeps every notice readable with the text at 200% at 360 px", async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 780 });
    await openAs(page, "/balanca/tickets", everyNotice());
    await page.evaluate(() => {
      document.documentElement.style.fontSize = "200%";
    });
    const notices = await openNotices(page, 6);
    await waitForAnimations(page);

    for (const card of await notices.getByRole("listitem").all()) {
      const outside = await card.evaluate((element) => {
        const edge = element.getBoundingClientRect();
        return [...element.querySelectorAll("*")]
          .filter((each) => !each.classList.contains("sr-only"))
          .map((each) => ({ text: each.textContent, box: each.getBoundingClientRect() }))
          .filter(({ box }) => box.width > 0)
          .filter(({ box }) => box.left < edge.left - 1 || box.right > edge.right + 1)
          .map(({ text }) => text);
      });
      expect(outside).toEqual([]);
    }
    expect(await notices.evaluate((element) => element.scrollWidth - element.clientWidth)).toBeLessThanOrEqual(0);
  });

  test("works with the keyboard only and gives the focus back", async ({ page }) => {
    await openAs(page, "/balanca/tickets", everyNotice());
    const bell = bellOf(page);
    await expect(bell).toHaveAccessibleName("Avisos: 6");
    await bell.focus();
    await page.keyboard.press("Enter");
    const notices = page.getByRole("dialog", { name: "Avisos" });
    await expect(notices).toBeVisible();

    const review = notices.getByRole("link", { name: /Exclusões e alterações para revisar/ });
    await expect(async () => {
      await page.keyboard.press("Tab");
      await expect(review).toBeFocused({ timeout: 100 });
    }).toPass({ timeout: 5_000 });
    await page.keyboard.press("Escape");

    await expect(notices).toHaveCount(0);
    await expect(bell).toBeFocused();
  });

  test("follows a notice to its screen, closes, and keeps the notice while its cause stays", async ({ page }) => {
    await openAs(page, "/balanca/tickets", everyNotice());
    const notices = await openNotices(page, 6);

    await notices.getByRole("link", { name: /Excluídos sem motivo/ }).click();

    await expect(page).toHaveURL(/\/balanca\/revisao\?aba=exclusoes&mostrar=sem-motivo$/);
    await expect(notices).toHaveCount(0);
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 6");
  });

  test("filters by category", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets", everyNotice());
    const notices = await openNotices(page, 6);
    const filter = notices.getByRole("group", { name: "Filtrar por categoria" });
    await expect(filter.getByRole("button")).toHaveText(["Todos 6", "Balança 2", "Tickets 3", "Notas 1"]);

    await filter.getByRole("button", { name: "Tickets 3" }).click();

    await expect(filter.getByRole("button", { name: "Tickets 3" })).toHaveAttribute("aria-pressed", "true");
    await expect(notices.getByRole("listitem")).toHaveCount(3);
    await waitForAnimations(page);
    await expectAccessible(page);
  });

  test("opens the tickets of a situation over other filters, and the codes from a target of their own", async ({
    page,
  }) => {
    await openAs(page, "/balanca/tickets?sentido=inbound&busca=ABC", everyNotice());
    let notices = await openNotices(page, 6);
    await waitForAnimations(page);
    const card = notices.getByRole("listitem").filter({ hasText: "Aguardando vínculo" });
    const box = (await card.boundingBox())!;
    const list = page.waitForRequest((request) => new URL(request.url()).searchParams.get("stock_status") === "awaiting_links");
    await card.click({ position: { x: box.width - 10, y: box.height / 2 } });

    await expect(page).toHaveURL(/\/balanca\/tickets\?situacao=awaiting_links&periodo=todos$/);
    const query = new URL((await list).url()).searchParams;
    expect([query.get("direction"), query.get("search"), query.get("from")]).toEqual([null, null, null]);
    await expect(page.getByPlaceholder("Buscar por código, placa, nome ou documento")).toHaveValue("");

    notices = await openNotices(page, 6);
    await notices.getByRole("link", { name: "Vincular códigos" }).click();
    await expect(page).toHaveURL(/\/balanca\/codigos\/participantes/);
  });

  test("leads from the negative balances to the list they counted", { tag: "@visual" }, async ({ page }) => {
    await openAs(page, "/balanca/tickets", {
      ...everyNotice(),
      "GET /stock-balances": (request) => {
        const query = new URL(request.url()).searchParams;
        const isCounted = query.get("negative") === "true" && query.get("exclude_closed_harvests") === "true";
        return { status: 200, body: { data: [], meta: { page: 1, per_page: 1, total: isCounted ? 2 : 0 } } };
      },
    });
    const notices = await openNotices(page, 7);
    await waitForAnimations(page);
    await expectAccessible(page);

    await notices.getByRole("link", { name: /Saldos negativos/ }).click();

    await expect(page).toHaveURL(/\/estoque\/saldos\?negativo=sim/);
    await expect(page.getByText("Mostrando só os saldos abaixo de zero.")).toBeVisible();
  });

  test("leaves the focus in the dialog that the certificate notice opens", async ({ page }) => {
    await openAs(page, "/balanca/tickets", everyNotice());
    const notices = await openNotices(page, 6);

    await notices.getByRole("link", { name: /Certificado digital/ }).click();

    const dialog = page.getByRole("dialog", { name: "Trocar certificado digital" });
    await expect(dialog).toBeVisible();
    await expect(notices).toHaveCount(0);
    await waitForAnimations(page);
    expect(await dialog.evaluate((element) => element.contains(document.activeElement))).toBe(true);
  });

  test("is a target of 44 px on a phone, beside the user menu, and leaves room for the company", async ({ page }) => {
    await openAs(page, "/balanca/tickets", everyNotice());
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 6");
    const bell = (await bellOf(page).boundingBox())!;
    const user = (await page.getByRole("banner").getByRole("button").last().boundingBox())!;
    const company = (await page.getByRole("banner").getByText(owner.name, { exact: true }).boundingBox())!;

    expect(bell.x + bell.width).toBeLessThanOrEqual(user.x + 1);
    expect(user.x - (bell.x + bell.width)).toBeLessThan(10);
    expect(company.width).toBeGreaterThan(48);
    if (isPhone(page)) {
      expect(bell.width).toBeGreaterThanOrEqual(43.99);
      expect(bell.height).toBeGreaterThanOrEqual(43.99);
    }
  });
});
