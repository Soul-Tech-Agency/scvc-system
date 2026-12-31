import { expect, test, type Page } from "@playwright/test";

import { EMPLOYEE_ID, PARTNER_ID, anEmployee } from "@/features/staff/test/factories";
import { aPartnerDetail } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { dialogOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

type Schedule = { starts_on: string; minutes: number[] };

async function choose(page: Page, item: string) {
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: item }).click();
}

test("the expected hours and an absence are registered on the employee's page", { tag: "@visual" }, async ({ page }) => {
  let schedules: Schedule[] = [];
  const absences: unknown[] = [];
  await page.clock.setFixedTime(new Date("2026-10-16T15:00:00Z"));
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /employees/*": () => ({ status: 200, body: { data: anEmployee() } }),
    "GET /partners/*": () => ({
      status: 200,
      body: { data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", types: ["employee"] }) },
    }),
    "GET /employees/*/work-schedules": () => ({ status: 200, body: { data: schedules } }),
    "PUT /employees/*/work-schedules/*": (request, [, startsOn]) => {
      const saved = { starts_on: startsOn, ...(request.postDataJSON() as { minutes: number[] }) };
      schedules = [saved];
      return { status: 200, body: { data: saved } };
    },
    "DELETE /employees/*/work-schedules/*": () => {
      schedules = [];
      return { status: 204 };
    },
    "POST /employees/*/absences": (request) => {
      absences.push(request.postDataJSON());
      return { status: 201, body: { data: { id: "a1", ...(request.postDataJSON() as object) } } };
    },
  });
  await page.goto(`/funcionarios/${EMPLOYEE_ID}`);
  await waitForHydration(page);
  const dialog = page.getByRole("dialog");

  await choose(page, "Horário previsto");
  await expect(dialog.getByLabel("Vale a partir de")).toBeFocused();
  await expect(dialog.getByLabel("Vale a partir de")).toHaveValue("01/10/2026");
  await dialog.getByLabel("Segunda").fill("800");
  await dialog.getByRole("button", { name: "Copiar segunda até sexta" }).click();
  await dialog.getByLabel("Sábado").fill("4");
  await dialog.getByLabel("Domingo").fill("0");
  await expect(dialog.getByLabel("Sábado")).toHaveValue("4h00");
  await expect(dialog.getByText("44h00")).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
  await dialog.getByRole("button", { name: "Salvar" }).click();
  await expect(page.getByText("Horário salvo.")).toBeVisible();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByRole("button", { name: "Mais ações" })).toBeFocused();
  expect(schedules).toEqual([{ starts_on: "2026-10-01", minutes: [480, 480, 480, 480, 480, 240, 0] }]);

  await choose(page, "Horário previsto");
  await expect(dialog.getByText("Desde 01/10/2026 · 44h00 por semana")).toBeVisible();
  expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
  await dialog.getByRole("button", { name: "Remover o horário desde 01/10/2026" }).click();
  await expect(page.getByRole("dialog", { name: "Remover o horário desde 01/10/2026?" })).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Voltar" })).toBeFocused();
  expect(await wcagViolations(page)).toEqual([]);
  await dialog.getByRole("button", { name: "Remover", exact: true }).click();
  await expect(page.getByText("Horário removido.")).toBeVisible();
  await expect(dialog.getByText("Horários já cadastrados")).toHaveCount(0);
  await dialog.getByRole("button", { name: "Cancelar" }).click();

  await choose(page, "Registrar ausência");
  await dialog.getByRole("radio", { name: "Férias" }).click();
  await dialog.getByLabel("Primeiro dia").fill("19/10/2026");
  await expect(dialog.getByLabel("Último dia")).toHaveValue("19/10/2026");
  await dialog.getByLabel("Último dia").fill("30/10/2026");
  await expect(dialog.getByText("12 dias.")).toBeVisible();
  expect(await wcagViolations(page)).toEqual([]);
  expect(await dialogOverflow(dialog)).toBeLessThanOrEqual(0);
  await dialog.getByRole("button", { name: "Registrar" }).click();
  await expect(page.getByText("Ausência registrada.")).toBeVisible();
  expect(absences).toEqual([{ kind: "vacation", starts_on: "2026-10-19", ends_on: "2026-10-30" }]);
});
