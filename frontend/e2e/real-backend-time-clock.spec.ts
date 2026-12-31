import { execFileSync } from "node:child_process";

import { expect, test, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  monthsAgo,
  newPartner,
  newWorld,
  picture,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const PSQL = process.env.E2E_PSQL;

async function dayLaborer(world: World, name: string, extra: Record<string, unknown> = {}): Promise<string> {
  const partner = await newPartner(world, name, "employee");
  const employee = await api<{ id: string }>(world, "post", "/employees", {
    partner_id: partner.id,
    kind: "day_laborer",
    job_title: "Ajudante",
    admitted_on: `${monthsAgo(2)}-01`,
    ...extra,
  });
  return employee.id;
}

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

test("chooses who shows in the day view without a punch", async ({ page }) => {
  test.setTimeout(120_000);
  const world = await newWorld(page, "diarista");
  const id = await dayLaborer(world, "Diarista Inventado");

  await open(page, `/funcionarios/${id}/editar`);
  await expect(page.getByRole("radio", { name: /^Conforme o tipo/ })).toBeChecked();
  await expect(page.getByRole("radio", { name: /^Aparece só quando bate o ponto/ })).toBeVisible();
  await page.getByRole("radio", { name: /^Aparece mesmo sem marcação/ }).check();
  await checkAccessible(page);
  await picture(page, "22-ponto-do-dia-opcoes");
  await page.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(page).toHaveURL(new RegExp(`/funcionarios/${id}$`));

  await open(page, "/ponto");
  await expect(page.getByRole("row", { name: /Diarista Inventado/ })).toContainText("Sem marcação ainda");
});

test("keeps a month with an unchecked Entrada or Saída pick open and warns on the page to print", async ({
  page,
}) => {
  test.skip(!PSQL, "Needs E2E_PSQL to date the punches in the month before.");
  test.setTimeout(150_000);
  const world = await newWorld(page, "ponto");
  const id = await dayLaborer(world, "Ajudante Inventado", { user_id: world.userId });
  const punch = async (data: Record<string, unknown>) =>
    (await api<{ id: string }>(world, "post", "/time-punches", data)).id;
  const openEntry = await punch({});
  const picked = await punch({ role: "entrada" });
  const out = await punch({});
  await api(world, "post", `/time-punches/${openEntry}/disregard`, { reason: "Marcação feita por engano" }, 200);
  const month = monthsAgo(1);
  for (const [punchId, time] of [
    [picked, "08:00"],
    [out, "17:00"],
  ]) {
    const updated = execFileSync(
      "psql",
      [PSQL ?? "", "-Atc", `UPDATE staff.time_punches SET punched_at = '${month}-10T${time}:00-03:00' WHERE id = '${punchId}' RETURNING id`],
      { encoding: "utf8" },
    );
    expect(updated).toContain(punchId);
  }
  const [year, number] = month.split("-");
  const day = `10/${number}/${year}`;

  await open(page, "/ponto");
  const strip = page.getByRole("status").filter({ hasText: "Marcações para conferir (1)" });
  await expect(strip).toContainText(`Ajudante Inventado · ${day} · o funcionário escolheu Entrada ou Saída`);
  await checkAccessible(page);
  await picture(page, "23-ponto-escolha-a-conferir");
  await page.setViewportSize({ width: 360, height: 800 });
  await expect(strip).toBeVisible();
  await picture(page, "24-ponto-do-dia-celular");
  await page.setViewportSize({ width: 1280, height: 720 });

  await open(page, `/funcionarios/${id}/ponto?mes=${month}`);
  await page.getByRole("button", { name: /^Fechar o mês de / }).click();
  const dialog = page.getByRole("dialog", { name: /^Fechar o mês de / });
  await expect(
    dialog.getByText("Falta conferir a Entrada ou Saída escolhida nestes dias. Confira e feche o mês de novo:"),
  ).toBeVisible();
  await expect(dialog.getByRole("listitem")).toHaveText(day);
  await expect(dialog.getByRole("button", { name: "Fechar mês" })).toHaveCount(0);
  await checkAccessible(page);
  await picture(page, "25-ponto-mes-nao-fecha");
  await dialog.getByRole("button", { name: "Voltar", exact: true }).click();

  await page.getByRole("link", { name: /^Imprimir folha de / }).click();
  const warning = `Falta conferir a Entrada ou Saída escolhida pelo funcionário em: ${day}. As horas ainda podem mudar.`;
  await expect(page.getByText(/antes de imprimir\.$/)).toContainText(warning);
  await expect(page.getByRole("article")).toContainText(warning);
  await checkAccessible(page);
  await picture(page, "26-folha-para-imprimir");
});
