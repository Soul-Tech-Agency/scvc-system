import { expect, test } from "@playwright/test";

import { JOAO, ME_ID, aStep, anEntry, aTask } from "@/features/tasks/test/factories";
import { aUser, pageOf } from "@/test/factories";

import { wcagViolations, wcagViolationsWhileSelectIsOpen } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { dialogOverflow, horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test("adds, ticks and puts the steps of a task in order by keyboard, at every width", { tag: "@visual" }, async ({ page }) => {
  const task = aTask({ id: "task-1", status: "in_progress", responsibles: [JOAO] });
  let steps = [aStep("Medir", true), aStep("Pedir o preço de cada loja da cidade e das cidades vizinhas, com o frete de cada uma")];
  const answer = (status = 200) => ({ status, body: { data: steps } });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ user: aUser({ id: ME_ID, name: "Ana Souza" }) }),
    "GET /tasks/*": () => ({ status: 200, body: { data: task } }),
    "GET /tasks/*/steps": () => answer(),
    "GET /tasks/*/files": () => ({ status: 200, body: { data: [] } }),
    "GET /tasks/*/timeline": () => ({ status: 200, body: { data: [anEntry()], next_cursor: null } }),
    "GET /purchase-requests": () => ({ status: 200, body: pageOf([]) }),
    "POST /tasks/*/steps": (request) => {
      steps = [...steps, aStep((request.postDataJSON() as { text: string }).text)];
      return answer(201);
    },
    "PATCH /tasks/*/steps/*": (request) => {
      const body = request.postDataJSON() as { position?: number; done?: boolean };
      const id = decodeURIComponent(new URL(request.url()).pathname.split("/").at(-1) ?? "");
      const others = steps.filter((step) => step.id !== id);
      const own = steps.filter((step) => step.id === id);
      steps = body.position
        ? [...others.slice(0, body.position - 1), ...own, ...others.slice(body.position - 1)]
        : steps.map((step) => (step.id === id ? aStep(step.text, body.done) : step));
      return answer();
    },
  });
  await page.goto("/tarefas/task-1");
  await waitForHydration(page);

  await expect(page.getByText("1 de 2", { exact: true })).toBeVisible();
  const field = page.getByRole("textbox", { name: "Novo passo" });
  await field.fill("Comprar");
  await page.keyboard.press("Enter");
  await expect(page.getByText("1 de 3", { exact: true })).toBeVisible();
  await expect(field).toBeFocused();
  await page.getByRole("checkbox", { name: "Comprar" }).focus();
  await page.keyboard.press("Space");
  await expect(page.getByText("2 de 3", { exact: true })).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

  await page.getByRole("button", { name: "Ações do passo Comprar" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("menuitem", { name: "Renomear" })).toBeFocused();
  expect(await wcagViolationsWhileSelectIsOpen(page)).toEqual([]);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("checkbox").nth(1)).toHaveAccessibleName("Comprar");
  await expect(page.getByRole("button", { name: "Ações do passo Comprar" })).toBeFocused();

  await page.setViewportSize({ width: 320, height: 700 });
  for (const [entry, role] of [["Renomear", "dialog"], ["Remover", "alertdialog"]] as const) {
    await page.getByRole("button", { name: /^Ações do passo Pedir/ }).click();
    await page.getByRole("menuitem", { name: entry }).click();
    const dialog = page.getByRole(role);
    await expect(dialog).toBeVisible();
    expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
    await page.keyboard.press("Escape");
    await expect(dialog).toBeHidden();
  }
});
