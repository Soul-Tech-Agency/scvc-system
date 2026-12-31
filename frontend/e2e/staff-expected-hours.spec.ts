import { expect, test, type Page } from "@playwright/test";

import {
  EMPLOYEE_ID,
  PARTNER_ID,
  aClosing,
  aComparedSheet,
  aDay,
  aMark,
  aPair,
  aSheet,
  anEmployee,
} from "@/features/staff/test/factories";
import { aPartnerDetail } from "@/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { dialogOverflow, horizontalOverflow, mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

type Schedule = { starts_on: string; minutes: number[]; updated_at: string };

const SAVED_AT = "2026-10-16T15:00:00.123456Z";
const NOVEMBER = "2026-11-04T13:00:00Z";
const TOTALS = "Previsto 100h00 · Trabalhado 89h04 · Diferença −10h56";

function aFullDay(date: string) {
  if (new Date(`${date}T12:00:00Z`).getUTCDay() === 0) return aDay(date, [], { expected_minutes: 0, difference_minutes: 0 });
  if (date === "2026-10-12") return aDay(date, [], { expected_minutes: 0, difference_minutes: 0, situation: "holiday" });
  if (date === "2026-10-14") {
    return aDay(date, [aPair("2026-10-15T01:00:00Z", "2026-10-15T09:00:00Z")], { expected_minutes: 480, difference_minutes: 0 });
  }
  const start = `${date}T10:58:00Z`;
  const morning = aPair(start, `${date}T14:30:00Z`, { entrada: aMark(start, { adjusted: date === "2026-10-08" }) });
  const afternoon = aPair(`${date}T16:00:00Z`, `${date}T20:32:00Z`);
  return aDay(date, [morning, afternoon], { expected_minutes: 480, difference_minutes: 4 });
}

async function choose(page: Page, item: string) {
  await page.getByRole("button", { name: "Mais ações" }).click();
  await page.getByRole("menuitem", { name: item }).click();
}

test("the expected hours and an absence are registered on the employee's page", { tag: "@visual" }, async ({ page }) => {
  let schedules: Schedule[] = [];
  const versions: (string | null)[] = [];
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
      const { minutes, updated_at } = request.postDataJSON() as { minutes: number[]; updated_at: string | null };
      versions.push(updated_at);
      const saved = { starts_on: startsOn, minutes, updated_at: SAVED_AT };
      schedules = [saved];
      return { status: 200, body: { data: saved } };
    },
    "DELETE /employees/*/work-schedules/*": (request) => {
      versions.push(new URL(request.url()).searchParams.get("updated_at"));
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
  expect(schedules).toEqual([{ starts_on: "2026-10-01", minutes: [480, 480, 480, 480, 480, 240, 0], updated_at: SAVED_AT }]);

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
  expect(versions).toEqual([null, SAVED_AT]);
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

test("the month's sheet compares the hours, and an absence is removed from one of its days", { tag: "@visual" }, async ({ page }) => {
  let sheet = aComparedSheet();
  await page.clock.setFixedTime(new Date(NOVEMBER));
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /employees/*": () => ({ status: 200, body: { data: anEmployee() } }),
    "GET /employees/*/time-sheets/*": () => ({ status: 200, body: { data: sheet, meta: { server_time: NOVEMBER } } }),
    "DELETE /absences/*": (_, [id]) => {
      sheet = aComparedSheet({
        days: sheet.days.map((day) => (day.absence_id === id ? { ...day, situation: null, absence_id: null } : day)),
        absences: sheet.absences.filter((absence) => absence.id !== id),
      });
      return { status: 204 };
    },
  });
  await page.goto(`/funcionarios/${EMPLOYEE_ID}/ponto?mes=2026-10`);
  await waitForHydration(page);
  await expect(page.getByRole("region", { name: "Outubro" })).toContainText(TOTALS);
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);

  const actions = page.getByRole("button", { name: "Ações do dia 20/10/2026" });
  await actions.click();
  await page.getByRole("menuitem", { name: "Remover ausência" }).click();
  const question = page.getByRole("alertdialog", { name: "Remover a ausência?" });
  await expect(question).toContainText("Férias de 19/10 a 30/10. O período inteiro é removido.");
  expect(await wcagViolations(page)).toEqual([]);
  await question.getByRole("button", { name: "Remover" }).click();
  await expect(page.getByText("Ausência removida.")).toBeVisible();
  await expect(question).toHaveCount(0);
  await actions.click();
  await expect(page.getByRole("menuitem", { name: "Registrar ausência" })).toBeVisible();
});

test("the employee sees the same hours in Meu ponto", { tag: "@visual" }, async ({ page }) => {
  await page.clock.setFixedTime(new Date(NOVEMBER));
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /employees/me": () => ({ status: 200, body: { data: anEmployee() } }),
    "GET /employees/me/time-sheets/*": () => ({
      status: 200,
      body: { data: aComparedSheet(), meta: { server_time: NOVEMBER, last_punch_id: null } },
    }),
  });
  await page.goto("/meu-ponto?mes=2026-10");
  await waitForHydration(page);
  await expect(page.getByRole("region", { name: "Outubro" })).toContainText(TOTALS);
  await expect(page.getByRole("listitem").filter({ hasText: "14 qua" })).toContainText("Falta justificada");
  expect(await wcagViolations(page)).toEqual([]);
  expect(await horizontalOverflow(page)).toBeLessThanOrEqual(0);
});

test("the sheet of a 31-day month prints on one page, and a longer one goes on to the next", async ({ page }, info) => {
  test.skip(info.project.name !== "desktop", "the paper is the same at every width");
  const days = Array.from({ length: 31 }, (_, index) => aFullDay(`2026-10-${String(index + 1).padStart(2, "0")}`));
  const compared = aSheet({
    days,
    closing: aClosing({ month: "2026-10", signed_on: "2026-11-03", created_at: "2026-11-03T13:12:00Z" }),
    totals: {
      until: "2026-10-31",
      hours: { expected_minutes: 12_480, worked_minutes: 12_580, difference_minutes: 100, from: "2026-10-01" },
      situations: [{ situation: "holiday", days: 1 }],
    },
  });
  let sheet = compared;
  await page.clock.setFixedTime(new Date(NOVEMBER));
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /employees/*/time-sheets/*": () => ({ status: 200, body: { data: sheet, meta: { server_time: NOVEMBER } } }),
  });
  const printedPages = async () => {
    await page.goto(`/funcionarios/${EMPLOYEE_ID}/ponto/2026-10/folha`);
    await expect(page.getByRole("table", { name: "Marcações de José da Silva em outubro de 2026" })).toBeVisible();
    await page.evaluate(() => document.fonts.ready.then(() => undefined));
    const pdf = await page.pdf({
      format: "A4",
      preferCSSPageSize: true,
      margin: { top: "10mm", bottom: "10mm", left: "15mm", right: "15mm" },
    });
    return pdf.toString("latin1").match(/\/Type\s*\/Page\b/g)?.length;
  };

  expect(await printedPages()).toBe(1);
  const plain = days.map((day) => ({ ...day, expected_minutes: null, difference_minutes: null, situation: null }));
  sheet = { ...compared, days: plain, totals: null };
  expect(await printedPages()).toBe(1);
  sheet = {
    ...compared,
    days: days.map((day) => ({ ...day, disregarded: [{ punch_id: `extra-${day.date}`, at: `${day.date}T15:41:00Z` }] })),
  };
  expect(await printedPages()).toBe(2);
});
