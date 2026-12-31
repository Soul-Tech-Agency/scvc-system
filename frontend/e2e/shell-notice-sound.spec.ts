import { expect, test, type Page } from "@playwright/test";

import { aFiscalProfile } from "@/features/fiscal/test/factories";
import { aCompany } from "@/test/factories";

import { SCHEDULED } from "./party-purge-mock";
import { waitForAnimations } from "./support/axe";
import { owner, signedIn, type Handlers } from "./support/mock-api";
import { openNotices } from "./support/notices";
import { expectAccessible, isPhone, openAs, weighing } from "./weighing-mock";

const ONE_REFRESH = 61_000;

type Counts = { removals: number; changes: number; reasons_pending: number; awaiting_links?: number };

function counting(counts: Counts): Handlers {
  return weighing({
    "GET /scale-reviews/summary": () => ({ status: 200, body: { data: { can_decide: true, ...counts } } }),
  });
}

async function listen(page: Page): Promise<{ sounds: () => Promise<string[]>; messages: string[] }> {
  const messages: string[] = [];
  page.on("console", (message) => {
    if (/audio/i.test(message.text())) messages.push(message.text());
  });
  page.on("pageerror", (error) => messages.push(error.message));
  await page.clock.install();
  await page.addInitScript(() => {
    const sounds: string[] = [];
    Object.assign(window, { sounds });
    const start = OscillatorNode.prototype.start;
    OscillatorNode.prototype.start = function (at = 0) {
      const isFirst = at - this.context.currentTime < 0.05;
      const pitch = Math.round(this.frequency.value);
      if (isFirst && pitch === 659) sounds.push("notice");
      if (isFirst && pitch === 440) sounds.push("urgent");
      start.call(this, at);
    };
  });
  return {
    sounds: () => page.evaluate(() => (window as unknown as { sounds: string[] }).sounds),
    messages,
  };
}

const bellOf = (page: Page) => page.getByRole("banner").getByRole("button", { name: /^Avisos/ });

async function firstRead(page: Page, open: () => Promise<unknown>): Promise<void> {
  const summary = page.waitForResponse((response) => response.url().includes("/scale-reviews/summary"));
  await open();
  await (await summary).finished();
  await expect(bellOf(page)).toHaveAccessibleName("Avisos");
}

async function touch(page: Page): Promise<void> {
  await page.getByRole("heading", { level: 1 }).click();
}

async function refresh(page: Page): Promise<void> {
  await page.clock.fastForward(ONE_REFRESH);
}

async function comeBack(page: Page): Promise<void> {
  await page.clock.fastForward(10 * ONE_REFRESH);
  await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange", { bubbles: true })));
}

async function setHidden(page: Page, isHidden: boolean): Promise<void> {
  await page.evaluate((hidden) => {
    if (hidden) Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
    else Reflect.deleteProperty(document, "visibilityState");
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
  }, isHidden);
}

async function settle(page: Page): Promise<void> {
  await page.waitForTimeout(2_000);
}

test.describe("the sound of the notices", () => {
  test("sounds once for something new, and never on opening, changing the page or the company, or going down", async ({
    page,
  }) => {
    const counts = { removals: 2, changes: 0, reasons_pending: 0 };
    const { sounds, messages } = await listen(page);
    await openAs(page, "/balanca/tickets", counting(counts));
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 1");
    await touch(page);
    await settle(page);
    expect(await sounds()).toEqual([]);

    counts.reasons_pending = 1;
    await refresh(page);
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 2");
    await expect.poll(sounds).toEqual(["notice"]);

    const notices = await openNotices(page, 2);
    await notices.getByRole("link", { name: /para revisar/ }).click();
    await expect(page).toHaveURL(/\/balanca\/revisao/);
    counts.removals = 1;
    await refresh(page);
    await settle(page);
    expect(await sounds()).toEqual(["notice"]);

    await page.reload();
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 2");
    await touch(page);
    await settle(page);
    expect(await sounds()).toEqual([]);
    expect(messages).toEqual([]);
  });

  test("sounds for one more ticket where others already wait, once, and not after a reload", async ({ page }) => {
    const counts: Counts = { removals: 0, changes: 0, reasons_pending: 0, awaiting_links: 3 };
    const { sounds } = await listen(page);
    await openAs(page, "/balanca/tickets", counting(counts));
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 1");
    await touch(page);

    counts.awaiting_links = 4;
    await refresh(page);
    await expect.poll(sounds).toEqual(["notice"]);
    const toasts = page.getByRole("region", { name: "Notificações" }).getByRole("listitem");
    await expect(toasts).toContainText("Aguardando vínculo.");
    await refresh(page);
    await settle(page);
    expect(await sounds()).toEqual(["notice"]);

    await page.reload();
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 1");
    await touch(page);
    await refresh(page);
    await settle(page);
    expect(await sounds()).toEqual([]);
    await expect(toasts).toHaveCount(0);
  });

  test("is silent when the company changes, with more notices there", async ({ page }) => {
    const { sounds } = await listen(page);
    await openAs(
      page,
      "/balanca/tickets",
      {
        ...weighing(),
        ...signedIn({ companies: [owner, aCompany({ id: "c9", name: "Cerealista Boa Vista" })] }),
        "GET /scale-reviews/summary": (request) => ({
          status: 200,
          body: {
            data: {
              can_decide: true,
              removals: request.headers()["x-company-id"] === owner.id ? 0 : 7,
              changes: 0,
              reasons_pending: 0,
            },
          },
        }),
      },
    );
    await touch(page);
    await page.getByRole("banner").getByRole("button", { name: /Cerealista Boa Safra/ }).click();
    await page.getByRole("button", { name: /Cerealista Boa Vista/ }).click();
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 1");
    await settle(page);

    expect(await sounds()).toEqual([]);
  });

  test("shows the notice in silence before the first click, and does not sound late", async ({ page }) => {
    const counts = { removals: 0, changes: 0, reasons_pending: 0 };
    const { sounds, messages } = await listen(page);
    await firstRead(page, () => openAs(page, "/balanca/tickets", counting(counts)));

    counts.removals = 1;
    await refresh(page);
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 1");
    await settle(page);
    await touch(page);
    await settle(page);

    expect(await sounds()).toEqual([]);
    expect(messages).toEqual([]);
  });

  test("sounds in one tab only", async ({ page, context }) => {
    const counts = { removals: 0, changes: 0, reasons_pending: 0 };
    const other = await context.newPage();
    const tabs = [page, other];
    const heard: Array<Awaited<ReturnType<typeof listen>>> = [];
    for (const tab of tabs) {
      heard.push(await listen(tab));
      await firstRead(tab, () => openAs(tab, "/balanca/tickets", counting(counts)));
      await touch(tab);
    }
    const all = async () => (await Promise.all(heard.map(({ sounds }) => sounds()))).flat();

    counts.removals = 1;
    await Promise.all(tabs.map(refresh));
    for (const tab of tabs) await expect(bellOf(tab)).toHaveAccessibleName("Avisos: 1");
    await Promise.all(tabs.map(settle));
    await expect.poll(all).toEqual(["notice"]);

    await Promise.all(tabs.map((tab) => tab.clock.fastForward(10_000)));
    await context.setOffline(true);
    for (const tab of tabs) await expect(tab.getByText(/Sem conexão com a internet\./)).toBeVisible();
    await Promise.all(tabs.map(settle));
    await expect.poll(all).toHaveLength(2);
    expect((await all()).sort()).toEqual(["notice", "urgent"]);
  });

  test("shows one grouped toast, in one tab, that opens the bell on the first new card", async ({ page, context }) => {
    const counts: Counts = { removals: 0, changes: 0, reasons_pending: 0 };
    const tabs = [page, await context.newPage()];
    for (const tab of tabs) {
      await listen(tab);
      await firstRead(tab, () => openAs(tab, "/balanca/tickets", counting(counts)));
      await touch(tab);
      await bellOf(tab).focus();
    }
    const toastOf = (tab: Page) => tab.getByRole("region", { name: "Notificações" }).getByRole("listitem");

    counts.removals = 1;
    counts.awaiting_links = 3;
    await Promise.all(tabs.map(refresh));
    for (const tab of tabs) await expect(bellOf(tab)).toHaveAccessibleName("Avisos: 2");
    const shown = async () => Promise.all(tabs.map((tab) => toastOf(tab).count()));
    await expect.poll(async () => (await shown()).sort()).toEqual([0, 1]);
    await settle(page);
    const totals = await shown();
    expect([...totals].sort()).toEqual([0, 1]);

    const tab = tabs[totals.indexOf(1)];
    await expect(toastOf(tab)).toContainText("2 avisos novos.");
    await expect(bellOf(tab)).toBeFocused();
    await tab.getByRole("button", { name: "Ver avisos" }).click();

    const notices = tab.getByRole("dialog", { name: "Avisos" });
    await expect(notices.getByRole("link", { name: /Exclusão para revisar/ })).toBeFocused();
    await expect(toastOf(tab)).toHaveCount(0);
  });

  test("sounds with every tab hidden, once and in one tab only", async ({ page, context }) => {
    const counts = { removals: 0, changes: 0, reasons_pending: 0 };
    const tabs = [page, await context.newPage()];
    const heard: Array<Awaited<ReturnType<typeof listen>>> = [];
    for (const tab of tabs) {
      heard.push(await listen(tab));
      await firstRead(tab, () => openAs(tab, "/balanca/tickets", counting(counts)));
      await touch(tab);
    }
    for (const tab of tabs) await setHidden(tab, true);
    const all = async () => (await Promise.all(heard.map(({ sounds }) => sounds()))).flat();
    await Promise.all(tabs.map(refresh));
    await Promise.all(tabs.map(settle));

    counts.removals = 1;
    await Promise.all(tabs.map(refresh));
    for (const tab of tabs) await expect(bellOf(tab)).toHaveAccessibleName("Avisos: 1");
    await Promise.all(tabs.map(settle));
    await expect.poll(all).toEqual(["notice"]);

    await Promise.all(tabs.map(refresh));
    for (const tab of tabs) await setHidden(tab, false);
    await Promise.all(tabs.map(settle));
    expect(await all()).toEqual(["notice"]);
  });

  test("has a switch inside the bell that turns it off and stays off", { tag: "@visual" }, async ({ page }) => {
    const counts = { removals: 0, changes: 0, reasons_pending: 0 };
    const { sounds } = await listen(page);
    await openAs(page, "/balanca/tickets", counting(counts));
    let notices = await openNotices(page, 0);
    const control = notices.getByRole("switch", { name: "Som dos avisos" });
    await expect(control).toBeChecked();
    await page.clock.runFor(1_000);
    await waitForAnimations(page);
    await expectAccessible(page);

    await expect(control).toHaveAccessibleDescription("Desligado, os avisos continuam aparecendo, sem som. Vale só neste aparelho.");
    if (isPhone(page)) {
      const label = (await notices.getByText("Som dos avisos").boundingBox())!;
      const scope = (await notices.getByText("Desligado, os avisos continuam aparecendo, sem som. Vale só neste aparelho.").boundingBox())!;
      expect(scope.y + scope.height - label.y).toBeGreaterThanOrEqual(43.99);
    }
    await expect(async () => {
      await page.keyboard.press("Tab");
      await expect(control).toBeFocused({ timeout: 100 });
    }).toPass({ timeout: 5_000 });
    await page.keyboard.press("Space");
    await expect(control).not.toBeChecked();
    await page.keyboard.press("Escape");

    await firstRead(page, () => page.reload());
    await touch(page);
    counts.removals = 1;
    await refresh(page);
    await expect(bellOf(page)).toHaveAccessibleName("Avisos: 1");
    await settle(page);
    expect(await sounds()).toEqual([]);
    notices = await openNotices(page, 1);
    await expect(notices.getByRole("switch", { name: "Som dos avisos" })).not.toBeChecked();
  });

  test("writes on the screen everything that it sounds", async ({ page, context }) => {
    const counts = { removals: 0, changes: 0, reasons_pending: 0 };
    let expiresAt = "2099-01-10T12:00:00Z";
    let purge: typeof SCHEDULED | null = null;
    const { sounds } = await listen(page);
    await firstRead(page, () =>
      openAs(page, "/balanca/tickets", {
        ...counting(counts),
        "GET /company": () => ({ status: 200, body: { data: { ...owner, purge } } }),
        "GET /fiscal-profile": () => ({
          status: 200,
          body: { data: aFiscalProfile({ certificate: { owner: "BOA SAFRA LTDA:11222333000181", expires_at: expiresAt } }) },
        }),
      }),
    );
    await touch(page);
    await settle(page);

    counts.reasons_pending = 1;
    await comeBack(page);
    await expect.poll(sounds).toEqual(["notice"]);
    let notices = await openNotices(page, 1);
    await expect(notices.getByText("Excluído sem motivo")).toBeVisible();
    await page.keyboard.press("Escape");

    expiresAt = "2020-01-10T12:00:00Z";
    await comeBack(page);
    await expect.poll(sounds).toEqual(["notice", "urgent"]);
    notices = await openNotices(page, 2);
    await expect(notices.getByText(/^Venceu em 10\/01\/2020/)).toBeVisible();
    await page.keyboard.press("Escape");

    purge = SCHEDULED;
    await comeBack(page);
    await expect.poll(sounds).toEqual(["notice", "urgent", "urgent"]);
    await expect(page.getByRole("status").filter({ hasText: "Esta companhia será apagada em 10/01/2099" })).toBeVisible();

    await page.clock.fastForward(10_000);
    await context.setOffline(true);
    await expect.poll(sounds).toEqual(["notice", "urgent", "urgent", "urgent"]);
    await expect(page.getByRole("status").filter({ hasText: "Sem conexão com a internet." })).toBeVisible();
  });

  for (const reducedMotion of ["no-preference", "reduce"] as const) {
    test(`moves the bell a little for a new notice, with motion ${reducedMotion}`, async ({ page }) => {
      const counts = { removals: 0, changes: 0, reasons_pending: 0 };
      await page.emulateMedia({ reducedMotion });
      await listen(page);
      await firstRead(page, () => openAs(page, "/balanca/tickets", counting(counts)));
      await page.evaluate(() => {
        const moves: string[] = [];
        Object.assign(window, { moves });
        document.addEventListener("animationstart", (event) => moves.push(event.animationName));
      });

      counts.removals = 1;
      await refresh(page);
      await expect(bellOf(page)).toHaveAccessibleName("Avisos: 1");
      await page.clock.runFor(1_000);
      const moves = () => page.evaluate(() => (window as unknown as { moves: string[] }).moves.filter((name) => name === "bell"));

      if (reducedMotion === "reduce") expect(await moves()).toEqual([]);
      else await expect.poll(moves).toEqual(["bell"]);
    });
  }
});
