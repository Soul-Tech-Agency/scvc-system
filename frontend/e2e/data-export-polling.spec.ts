import { expect, test, type Page } from "@playwright/test";

import { wcagViolations } from "./support/axe";
import { horizontalOverflow } from "./support/mock-api";
import {
  STILL_BUILDING,
  building,
  exportsPage,
  openExports,
  reply,
} from "./data-export-mock";
import { aReadyExport } from "@/features/data_export/test/factories";

const STEP = 15_000;
const nowReady = aReadyExport({ id: building.id, company_name: building.company_name });
const READY_LINK = "Baixar .zip de Fazenda Santa Luzia, 48,3 MB";

async function askAgain(page: Page, reads: () => number) {
  const before = reads();
  await page.clock.runFor(STEP);
  const seen = await expect
    .poll(reads, { timeout: 2_000 })
    .toBeGreaterThan(before)
    .then(
      () => true,
      () => false,
    );
  if (seen) return;
  await page.clock.runFor(STEP);
  await expect.poll(reads, { timeout: 10_000 }).toBeGreaterThan(before);
}

async function pollUntil(page: Page, reads: () => number, target: number) {
  for (let guard = 0; reads() < target && guard < 60; guard += 1) await askAgain(page, reads);
}

test.describe("company data exports, waiting for the file", () => {
  test("asks again by itself, announces the file when it is ready, and stops asking", { tag: "@visual" }, async ({ page }) => {
    const { listReads } = await openExports(page, {
      clock: "installed",
      list: [
        reply(exportsPage([building])),
        reply(exportsPage([building])),
        reply(exportsPage([nowReady])),
      ],
    });
    await expect(page.getByText("Preparando")).toBeVisible();
    await expect(page.getByText("Montando o arquivo. Isso pode levar alguns minutos.")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await pollUntil(page, listReads, 2);
    await expect(page.getByText("Preparando")).toBeVisible();
    await pollUntil(page, listReads, 3);

    await expect(page.getByRole("link", { name: READY_LINK })).toBeVisible();
    await expect(page.getByRole("status").filter({ hasText: "O arquivo de Fazenda Santa Luzia está pronto." })).toHaveCount(1);
    await expect(page.getByText("Pronto", { exact: true })).toBeVisible();
    await expect(page.getByText("Montando o arquivo. Isso pode levar alguns minutos.")).toHaveCount(0);
    await expect(page.getByRole("button", { name: "Atualizar" })).toHaveCount(0);
    expect(await wcagViolations(page)).toEqual([]);

    const settled = listReads();
    await page.clock.runFor(10 * 60_000);
    expect(listReads()).toBe(settled);
  });

  test("does not offer Atualizar before the 10 minutes, then offers it with the module's promise", { tag: "@visual" }, async ({ page }) => {
    const { listReads } = await openExports(page, {
      clock: "installed",
      list: reply(exportsPage([building])),
    });
    await expect(page.getByText("Preparando")).toBeVisible();

    await pollUntil(page, listReads, 21);
    await expect(page.getByRole("button", { name: "Atualizar" })).toHaveCount(0);
    await expect(page.getByText(STILL_BUILDING)).toHaveCount(0);

    await pollUntil(page, listReads, 41);

    await expect(page.getByText(STILL_BUILDING)).toBeVisible();
    await expect(page.getByRole("button", { name: "Atualizar" })).toBeVisible();
    await expect(page.getByText("Preparando")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    const stopped = listReads();
    await page.clock.runFor(10 * 60_000);
    expect(listReads()).toBe(stopped);
  });

  test("asks once more on Atualizar without restarting the window, and moves the focus to the title when the file is ready", { tag: "@visual" }, async ({
    page,
  }) => {
    let finished = false;
    const { listReads } = await openExports(page, {
      clock: "installed",
      list: () => reply(exportsPage([finished ? nowReady : building])),
    });
    await expect(page.getByText("Preparando")).toBeVisible();
    await pollUntil(page, listReads, 41);
    const refresh = page.getByRole("button", { name: "Atualizar" });
    await expect(refresh).toBeVisible();
    const before = listReads();

    await refresh.focus();
    await page.keyboard.press("Enter");

    await expect.poll(listReads).toBe(before + 1);
    await expect(refresh).toBeFocused();
    await page.clock.runFor(2 * 60_000);
    expect(listReads()).toBe(before + 1);
    await expect(page.getByText(STILL_BUILDING)).toBeVisible();

    finished = true;
    await page.keyboard.press("Space");

    await expect(page.getByRole("link", { name: READY_LINK })).toBeVisible();
    await expect(page.getByRole("heading", { level: 1, name: "Dados exportados" })).toBeFocused();
    await expect(page.getByText(STILL_BUILDING)).toHaveCount(0);
    await expect(page.getByRole("status").filter({ hasText: "O arquivo de Fazenda Santa Luzia está pronto." })).toHaveCount(1);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("keeps the rows and shows the error above them when a poll fails, then recovers", { tag: "@visual" }, async ({ page }) => {
    const { listReads } = await openExports(page, {
      clock: "installed",
      list: [
        reply(exportsPage([building])),
        reply({ error: { code: "too_many_requests", message: "Muitas tentativas. Aguarde um minuto.", field: null } }, 429),
        reply(exportsPage([nowReady])),
      ],
    });
    await expect(page.getByText("Preparando")).toBeVisible();

    await pollUntil(page, listReads, 2);

    const message = page.getByText("Muitas tentativas. Aguarde um minuto.");
    await expect(message).toBeVisible();
    await expect(page.getByRole("main").getByText("Fazenda Santa Luzia", { exact: true })).toBeVisible();
    await expect(page.getByText("Preparando")).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);

    await pollUntil(page, listReads, 3);

    await expect(page.getByRole("link", { name: READY_LINK })).toBeVisible();
    await expect(message).toHaveCount(0);
  });
});
