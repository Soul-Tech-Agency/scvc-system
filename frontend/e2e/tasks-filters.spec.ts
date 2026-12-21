import { expect, test, type Page } from "@playwright/test";

import { AREA_ID, JOAO, aTask, anArea, aSummary } from "@/features/tasks/test/factories";
import { aUser, pageOf } from "@/test/factories";

import { waitForAnimations, wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

// QA lote 0 (6.26): the tasks list is the only screen migrated to renderMore/chips.
let taskQueries: URLSearchParams[] = [];

async function open(page: Page, path = "/tarefas") {
  taskQueries = [];
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ user: aUser({ name: "Ana Souza" }) }),
    "GET /areas": () => ({ status: 200, body: pageOf([anArea()]) }),
    "GET /sectors": () => ({ status: 200, body: pageOf([]) }),
    "GET /member-names": () => ({
      status: 200,
      body: pageOf([{ user_id: JOAO.user_id, name: JOAO.name ?? "" }]),
    }),
    "GET /tasks/people": () => ({
      status: 200,
      body: {
        data: [
          { kind: "member", id: "ana", name: "Ana Souza", access: true },
          { kind: "member", id: JOAO.user_id, name: "João Silva", access: true },
          { kind: "employee", id: "01960000-0000-7000-8000-0000000000f1", name: "Luiz Rocha", access: false },
          { kind: "member", id: "pedro", name: "Pedro Lima", access: true },
        ],
      },
    }),
    "GET /tasks/summary": () => ({ status: 200, body: { data: aSummary() } }),
    "GET /tasks": (request) => {
      taskQueries.push(new URL(request.url()).searchParams);
      return { status: 200, body: pageOf([aTask({ title: "Trocar lâmpada" })], 20) };
    },
  });
  await page.goto(path);
  await waitForHydration(page);
  await expect(page.getByText("Trocar lâmpada").first()).toBeVisible();
}

const isPhone = (page: Page) => (page.viewportSize()?.width ?? 1280) < 768;

test.describe("Tasks filters (lote 0)", () => {
  test("shows only the three main filters and no overflow at every width", { tag: "@visual" }, async ({ page }) => {
    await open(page);
    const bar = page.getByRole("group", { name: "Filtros da lista" });
    await expect(bar).toBeVisible();
    if (!isPhone(page)) {
      await expect(bar.getByRole("combobox", { name: /^Status/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Situação/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Responsável/ })).toBeVisible();
      await expect(bar.getByRole("button", { name: /^Mais filtros/ })).toBeVisible();
      await expect(bar.getByRole("combobox", { name: /^Prioridade/ })).toHaveCount(0);
      await expect(bar.getByRole("combobox", { name: /^Área/ })).toHaveCount(0);
      // none of the controls from 768 px stretches to the whole row
      const row = (await bar.boundingBox())!.width;
      for (const name of [/^Status/, /^Situação/, /^Responsável/]) {
        const box = (await bar.getByRole("combobox", { name }).boundingBox())!;
        expect(box.width).toBeLessThan(row * 0.6);
      }
    } else {
      await expect(bar.getByRole("button", { name: /^(Mais )?[Ff]iltros/ })).toBeVisible();
    }
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);
  });

  test("search is no wider than w-72 / lg:w-80 from 768 px (6.26)", async ({ page }) => {
    test.skip(isPhone(page), "desktop widths");
    await open(page);
    const search = (await page.getByRole("search", { name: "Buscar tarefas" }).boundingBox())!;
    const limit = (page.viewportSize()?.width ?? 0) >= 1024 ? 320 : 288;
    expect(search.width).toBeLessThanOrEqual(limit + 1);
  });

  test("applies a hidden filter at once on desktop, shows chip and count, and removes it", { tag: "@visual" }, async ({ page }) => {
    test.skip(isPhone(page), "desktop panel");
    await open(page);
    const trigger = page.getByRole("button", { name: /^Mais filtros/ });
    await expect(trigger).toHaveAttribute("aria-haspopup", "dialog");
    await expect(trigger).toHaveAttribute("aria-expanded", "false");
    await trigger.click();
    await expect(trigger).toHaveAttribute("aria-expanded", "true");
    const panel = page.getByRole("dialog", { name: "Mais filtros" });
    await expect(panel).toBeVisible();
    await waitForAnimations(page);
    expect(await wcagViolations(page)).toEqual([]);

    await panel.getByRole("combobox", { name: /^Prioridade/ }).click();
    await page.getByRole("option", { name: "Alta" }).click();
    await expect.poll(() => taskQueries.at(-1)?.get("priority")).toBe("high");
    await expect(page).toHaveURL(/prioridade=high/);
    await expect(page.getByRole("listbox")).toHaveCount(0);
    await expect(panel.getByRole("combobox", { name: /^Prioridade/ })).toHaveAttribute("aria-expanded", "false");

    await page.keyboard.press("Escape");
    await expect(panel).toBeHidden();
    await expect(trigger).toBeFocused();
    await expect(trigger).toHaveAccessibleName(/Mais filtros.*1.*filtros? ativos?/);

    const chips = page.getByRole("list", { name: "Filtros aplicados" });
    await expect(chips.getByRole("button", { name: "Prioridade: Alta (remover filtro)" })).toBeVisible();
    await chips.getByRole("button", { name: "Prioridade: Alta (remover filtro)" }).click();
    await expect(page).not.toHaveURL(/prioridade=/);
    await expect(trigger).toBeFocused();
  });

  test("a hidden filter coming from the URL is visible as chip and badge; Limpar restores defaults", { tag: "@visual" }, async ({ page }) => {
    await open(page, `/tarefas?area=${AREA_ID}&prioridade=high&busca=lamp`);
    const chips = page.getByRole("list", { name: "Filtros aplicados" });
    await expect(chips.getByRole("button", { name: /^Prioridade: Alta/ })).toBeVisible();
    await expect(chips.getByRole("button", { name: /^Área: Silos e Armazenagem/ })).toBeVisible();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
    expect(await wcagViolations(page)).toEqual([]);

    const clear = page.getByRole("button", { name: "Limpar filtros" });
    await clear.click();
    await expect(page).not.toHaveURL(/prioridade=|area=|busca=/);
    await expect(page.getByRole("textbox", { name: "Buscar tarefas" })).toBeFocused();
    await expect(chips).toHaveCount(0);
  });

  test("phone: the sheet opens, applies a draft and returns focus; no overflow", { tag: "@visual" }, async ({ page }) => {
    test.skip(!isPhone(page), "phone sheet");
    await open(page);
    const trigger = page.getByRole("button", { name: /^Filtros/ });
    await trigger.click();
    const sheet = page.getByRole("dialog", { name: "Filtros" });
    await expect(sheet).toBeVisible();
    await waitForAnimations(page);
    await expect(sheet.getByRole("heading", { name: "Principais" })).toBeVisible();
    await expect(sheet.getByRole("heading", { name: "Outros" })).toBeVisible();
    expect(await wcagViolations(page)).toEqual([]);
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

    await sheet.getByRole("combobox", { name: /^Prioridade/ }).click();
    await page.getByRole("option", { name: "Alta" }).click();
    // draft: nothing applied before "Aplicar"
    expect(taskQueries.at(-1)?.get("priority") ?? null).toBeNull();
    await sheet.getByRole("button", { name: "Aplicar" }).click();
    await expect(sheet).toBeHidden();
    await expect.poll(() => taskQueries.at(-1)?.get("priority")).toBe("high");
    await expect(page.getByRole("button", { name: /^Filtros/ })).toBeFocused();
    expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
  });
});
