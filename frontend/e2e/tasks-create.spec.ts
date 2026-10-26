import { expect, test } from "@playwright/test";

import { ANA, AREA_ID, JOAO, ME_ID, PEDRO, aTask, anArea } from "@/features/tasks/test/factories";
import { aUser, pageOf } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

test("registers a task in two steps and lands on it, accessible at every width", async ({ page }) => {
  let body: unknown = null;
  const created = aTask({ id: "new-task", title: "Trocar lâmpada da moega", responsibles: [JOAO] });
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn({ user: aUser({ id: ME_ID, name: "Ana Souza" }) }),
    "GET /areas": () => ({ status: 200, body: pageOf([anArea()]) }),
    "GET /areas/*": () => ({ status: 200, body: { data: anArea() } }),
    "GET /sectors": () => ({ status: 200, body: pageOf([]) }),
    "GET /member-names": () => ({
      status: 200,
      body: pageOf([ANA, JOAO, PEDRO].map((person) => ({ user_id: person.user_id, name: person.name ?? "" }))),
    }),
    "POST /tasks": (request) => {
      body = request.postDataJSON();
      return { status: 201, body: { data: created } };
    },
    "GET /tasks/*": () => ({ status: 200, body: { data: created } }),
  });
  await page.goto("/tarefas/nova");
  await waitForHydration(page);

  await expect(page.getByRole("heading", { level: 1, name: "Nova tarefa" })).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

  await page.getByRole("textbox", { name: "Tarefa" }).fill("Trocar lâmpada da moega");
  await expect(page.getByRole("combobox", { name: "Área" })).toHaveText(/Silos e Armazenagem/);
  await page.getByRole("button", { name: "Continuar" }).click();

  await expect(page.getByRole("combobox", { name: "Quem pediu" })).toHaveText(/Ana Souza/);
  await page.getByRole("combobox", { name: "Responsáveis" }).click();
  await page.getByRole("option", { name: "João Silva" }).click();
  await page.keyboard.press("Escape");
  await page.getByRole("radio", { name: "Alta" }).click();
  expect(await wcagViolations(page)).toEqual([]);
  await page.getByRole("button", { name: "Registrar tarefa" }).click();

  await expect(page).toHaveURL(/\/tarefas\/new-task$/);
  await expect(page.getByText("Tarefa registrada.")).toBeVisible();
  expect(body).toEqual({
    title: "Trocar lâmpada da moega",
    area_id: AREA_ID,
    responsible_ids: [JOAO.user_id],
    priority: "high",
    requester_id: ME_ID,
  });
});
