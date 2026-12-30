import { expect, test } from "@playwright/test";

import { EMPLOYEE_ID, aClosing, aDay, aPair, aSheet, anEmployee } from "@/features/staff/test/factories";

import { wcagViolations } from "./support/axe";
import { waitForHydration } from "./support/hydration";
import { mockApi, owner, signedIn, storeActiveCompany } from "./support/mock-api";

const NOW = "2026-11-04T13:00:00Z";
const MORNING = aPair("2026-10-16T10:58:00Z", "2026-10-16T14:30:00Z");
const OPEN = aPair("2026-10-16T16:00:00Z", null, { incomplete: true });
const FIXED = aPair("2026-10-16T16:00:00Z", "2026-10-16T20:32:00Z");

test("the month closes only after the missing punch is corrected, and the owner reopens it", async ({ page }) => {
  let corrected = false;
  let closing: ReturnType<typeof aClosing> | null = null;
  const closes: unknown[] = [];
  const reopens: unknown[] = [];
  const sheet = () =>
    aSheet({
      days: [aDay("2026-10-16", [MORNING, corrected ? FIXED : OPEN], { incomplete: !corrected })],
      closing,
    });
  await page.clock.setFixedTime(new Date(NOW));
  await storeActiveCompany(page, owner.id);
  await mockApi(page, {
    ...signedIn(),
    "GET /employees/*": () => ({ status: 200, body: { data: anEmployee() } }),
    "GET /employees/*/time-sheets/*": () => ({ status: 200, body: { data: sheet(), meta: { server_time: NOW } } }),
    "POST /employees/*/time-sheets/*/close": (request) => {
      closes.push(request.postDataJSON());
      closing = aClosing({ month: "2026-10", signed_on: "2026-11-04", created_at: NOW });
      return { status: 200, body: { data: closing } };
    },
    "POST /employees/*/time-sheets/*/reopen": (request) => {
      reopens.push(request.postDataJSON());
      const reopened = aClosing({ month: "2026-10", reopened_at: NOW });
      closing = null;
      return { status: 200, body: { data: reopened } };
    },
  });
  await page.goto(`/funcionarios/${EMPLOYEE_ID}/ponto?mes=2026-10`);
  await waitForHydration(page);

  const dialog = page.getByRole("dialog");
  await page.getByRole("button", { name: "Fechar o mês de outubro de 2026" }).click();
  await expect(dialog.getByText("Falta marcação nestes dias.")).toBeVisible();
  await expect(dialog.getByText("16/10/2026")).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Fechar mês" })).toHaveCount(0);
  expect(await wcagViolations(page)).toEqual([]);
  await dialog.getByRole("button", { name: "Voltar" }).click();

  corrected = true;
  await page.reload();
  await waitForHydration(page);
  await page.getByRole("button", { name: "Fechar o mês de outubro de 2026" }).click();
  await dialog.getByRole("button", { name: "Fechar mês" }).click();
  await expect(page.getByText("Folha de outubro: mês fechado")).toBeVisible();
  expect(closes).toEqual([{ signed_on: "2026-11-04", confirm_long_days: false, confirm_roles_to_check: false, long_nights: [] }]);

  await page.getByRole("button", { name: "Reabrir o mês de outubro de 2026" }).click();
  await dialog.getByLabel("Motivo").fill("Corrigir a saída");
  await dialog.getByRole("button", { name: "Reabrir mês" }).click();
  await expect(page.getByText("Folha de outubro: aberta")).toBeVisible();
  expect(reopens).toEqual([{ reason: "Corrigir a saída" }]);
});
