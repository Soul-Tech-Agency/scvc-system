import { expect, test } from "@playwright/test";

import { company } from "./support/every-page";
import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import { api, checkAccessible, dayInBrasilia, picture } from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

type Bill = { id: string; machine_id: string | null; machine_name: string | null };

test("puts a machine on a farm's bill and finds its bills from the machine", async ({ page }) => {
  test.setTimeout(120_000);
  const farm = await company(page, "farm");
  const machine = await api<{ id: string }>(farm, "post", "/machines", { name: "Trator azul", kind: "tractor" });
  const category = await api<{ id: string }>(farm, "post", "/categories", { name: "Oficina E2E", kind: "expense" });
  const bill = (description: string, amount: number) =>
    api<Bill>(farm, "post", "/titles", {
      kind: "payable",
      description,
      category_id: category.id,
      installments: [{ due_on: dayInBrasilia(10), amount }],
    });
  const open = async (path: string) => {
    await page.goto(path);
    await waitForHydration(page);
  };
  const repair = await bill("Conserto do trator", 50_000);
  await bill("Energia do galpão", 70_000);
  const field = page.getByRole("combobox", { name: "Máquina (opcional)" });

  await open(`/financeiro/contas-a-pagar/${repair.id}/editar`);
  await field.click();
  await page.getByRole("option", { name: "Trator azul" }).click();
  await checkAccessible(page);
  await picture(page, "mq-01-maquina-na-conta");
  await page.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(page).toHaveURL(new RegExp(`/financeiro/contas-a-pagar/${repair.id}$`));
  await expect(page.getByText("Trator azul", { exact: true })).toBeVisible();
  expect(await api<Bill>(farm, "get", `/titles/${repair.id}`)).toMatchObject({
    machine_id: machine.id,
    machine_name: "Trator azul",
  });

  await open("/lavoura/maquinas");
  await page.getByRole("button", { name: "Ações da máquina Trator azul" }).click();
  await page.getByRole("menuitem", { name: "Ver contas desta máquina" }).click();
  await expect(page.getByRole("button", { name: "Máquina: Trator azul (remover filtro)" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Conserto do trator" })).toBeVisible();
  await expect(page.getByRole("link", { name: "Energia do galpão" })).toHaveCount(0);
  await checkAccessible(page);
  await picture(page, "mq-02-contas-da-maquina");

  await api(farm, "patch", `/machines/${machine.id}`, { active: false });
  await open(`/financeiro/contas-a-pagar/${repair.id}/editar`);
  await expect(field).toContainText("Trator azul");
});
