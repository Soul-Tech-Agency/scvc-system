import { expect, test, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  monthsAgo,
  newMember,
  newPartner,
  newWorld,
  picture,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

type Run = {
  id: string;
  day: string;
  title: string;
  status: string;
  concluded_by: { name: string | null } | null;
  concluded_at: string | null;
  items: { item_id: string; text: string; checked: boolean }[];
};

const LIST = "/tarefas/rotinas";
const ITEMS = [{ text: "Ração" }, { text: "Água" }];

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

const today = (reader: World) => api<Run[]>(reader, "get", "/routine-runs/mine?per_page=100");

async function routineWorld(page: Page, label: string) {
  const world = await newWorld(page, label);
  const area = await api<{ id: string }>(world, "post", "/areas", { name: "Animais" });
  return { world, areaId: area.id };
}

async function daily(world: World, areaId: string, userId: string) {
  const { id } = await api<{ id: string }>(world, "post", "/routines", {
    title: "Tratar as galinhas",
    area_id: areaId,
    responsibles: [{ kind: "member", id: userId }],
    recurrence: { kind: "daily" },
    items: ITEMS,
  });
  return id;
}

test("registers a daily routine for two people and shows it in the list and in the member's day", async ({
  page,
  browser,
}) => {
  test.setTimeout(150_000);
  const { world } = await routineWorld(page, "rotinanova");
  const partner = await newPartner(world, "Ajudante Inventado", "employee");
  await api(world, "post", "/employees", {
    partner_id: partner.id,
    kind: "day_laborer",
    job_title: "Tratador",
    admitted_on: `${monthsAgo(1)}-01`,
  });
  const member = await newMember(browser, world, ["task:read"]);

  await open(page, LIST);
  await page.getByRole("link", { name: "Nova rotina", exact: true }).click();
  await page.getByRole("textbox", { name: "Rotina", exact: true }).fill("Tratar as galinhas");
  await expect(page.getByRole("combobox", { name: "Área" })).toContainText("Animais");
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await page.getByRole("combobox", { name: "Responsáveis" }).click();
  await page.getByRole("option", { name: /^Membro E2E/ }).click();
  await page.getByRole("option", { name: /^Ajudante Inventado/ }).click();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: /^Remover Ajudante Inventado.* dos responsáveis$/ })).toBeVisible();
  await expect(page.getByRole("radio", { name: "Todo dia" })).toBeChecked();
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  for (const [index, { text }] of ITEMS.entries()) {
    await page.getByRole("button", { name: "Adicionar item" }).click();
    await page.getByRole("textbox", { name: `Item ${index + 1}`, exact: true }).fill(text);
  }
  await checkAccessible(page);
  await page.getByRole("button", { name: "Cadastrar rotina", exact: true }).click();
  await expect(page.getByText("Rotina cadastrada.").first()).toBeVisible();

  const row = page.getByRole("row").filter({ hasText: "Tratar as galinhas" });
  await expect(row).toContainText("Membro E2E");
  await checkAccessible(page);
  await picture(page, "rot-01-lista");
  const asMember: World = { ...world, request: member.page.context().request };
  const runs = await today(asMember);
  expect(runs.map((run) => [run.title, run.day, run.status])).toEqual([
    ["Tratar as galinhas", dayInBrasilia(), "pending"],
  ]);
  expect(runs[0]!.items.map((item) => item.text)).toEqual(["Ração", "Água"]);
  await member.page.context().close();
});

test("leaves a weekly routine of another day out of today", async ({ page }) => {
  const { world, areaId } = await routineWorld(page, "rotinasemanal");
  const tomorrow = new Date(`${dayInBrasilia(1)}T12:00:00Z`).getUTCDay() || 7;

  await open(page, `${LIST}/nova`);
  await page.getByRole("textbox", { name: "Rotina", exact: true }).fill("Conferir extintores");
  await expect(page.getByRole("combobox", { name: "Área" })).toContainText("Animais");
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await page.getByRole("combobox", { name: "Responsáveis" }).click();
  await page.getByRole("option").click();
  await page.keyboard.press("Escape");
  await page.getByRole("radio", { name: "Em dias da semana" }).check();
  const names = [
    "Segunda-feira",
    "Terça-feira",
    "Quarta-feira",
    "Quinta-feira",
    "Sexta-feira",
    "Sábado",
    "Domingo",
  ];
  await page
    .getByRole("group", { name: "Dias da semana" })
    .getByRole("checkbox", { name: names[tomorrow - 1]! })
    .check();
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await page.getByRole("button", { name: "Cadastrar rotina", exact: true }).click();
  await expect(page.getByText("Rotina cadastrada.").first()).toBeVisible();

  await expect(page.getByRole("row").filter({ hasText: "Conferir extintores" })).toContainText("Semanal:");
  expect(await today(world)).toEqual([]);
  const routines = await api<{ area: { id: string } }[]>(world, "get", "/routines");
  expect(routines.map((routine) => routine.area.id)).toEqual([areaId]);
});

test("keeps today's run as it was after the routine changes, and says so before saving", async ({ page }) => {
  const { world, areaId } = await routineWorld(page, "rotinamuda");
  const id = await daily(world, areaId, world.userId);
  const [before] = await today(world);

  await open(page, `${LIST}/${id}`);
  await expect(
    page.getByText("As mudanças valem a partir de amanhã. A execução de hoje, se houver, continua como estava."),
  ).toBeVisible();
  await page.getByRole("textbox", { name: "Rotina", exact: true }).fill("Tratar os porcos");
  await page.getByRole("textbox", { name: "Item 1", exact: true }).fill("Milho");
  await checkAccessible(page);
  await picture(page, "rot-02-alterar");
  await page.getByRole("button", { name: "Salvar", exact: true }).click();
  await expect(page.getByText("Alterações salvas.").first()).toBeVisible();

  await expect(page.getByRole("row").filter({ hasText: "Tratar os porcos" })).toBeVisible();
  expect(await today(world)).toEqual([before]);
});

test("removes a concluded routine from the list and keeps its run readable", async ({ page, browser }) => {
  test.setTimeout(150_000);
  const { world, areaId } = await routineWorld(page, "rotinaremove");
  const member = await newMember(browser, world, ["task:read"]);
  const people = await api<{ id: string; name: string }[]>(world, "get", "/tasks/people");
  const id = await daily(world, areaId, people.find((person) => person.name === "Membro E2E")!.id);
  const asMember: World = { ...world, request: member.page.context().request };
  const [run] = await today(asMember);
  await api(asMember, "post", `/routine-runs/${run!.id}/conclude`, { checked_item_ids: [run!.items[0]!.item_id] }, 200);
  await member.page.context().close();
  const read = () => api<Run>(world, "get", `/routine-runs/${run!.id}`);
  const concluded = await read();
  expect(concluded.status).toBe("done");
  expect(concluded.concluded_by?.name).toBe("Membro E2E");
  expect(concluded.concluded_at).not.toBeNull();
  expect(concluded.items.map((item) => [item.text, item.checked])).toEqual([
    ["Ração", true],
    ["Água", false],
  ]);

  await open(page, LIST);
  await page.getByRole("button", { name: "Ações da rotina Tratar as galinhas" }).click();
  await page.getByRole("menuitem", { name: "Remover", exact: true }).click();
  const confirm = page.getByRole("alertdialog", { name: "Remover a rotina Tratar as galinhas?" });
  await checkAccessible(page);
  await confirm.getByRole("button", { name: "Remover", exact: true }).click();
  await expect(page.getByText("Rotina removida.").first()).toBeVisible();
  await expect(page.getByRole("link", { name: "Tratar as galinhas" })).toHaveCount(0);
  await picture(page, "rot-03-removida");
  expect(await read()).toEqual(concluded);
  await open(page, `${LIST}/${id}`);
  await expect(page.getByRole("link", { name: "Voltar para Rotinas" })).toBeVisible();
});

test("hides routines from a member without the permission and shows them read only to who only reads", async ({
  page,
  browser,
}) => {
  test.setTimeout(150_000);
  const { world, areaId } = await routineWorld(page, "rotinaacesso");
  const id = await daily(world, areaId, world.userId);
  await open(page, "/tarefas");
  await expect(page.getByRole("link", { name: "Rotinas", exact: true })).toBeVisible();

  const outsider = await newMember(browser, world, ["task:read"]);
  await open(outsider.page, "/tarefas");
  await expect(outsider.page.getByRole("link", { name: "Tarefas", exact: true }).first()).toBeVisible();
  await expect(outsider.page.getByRole("link", { name: "Rotinas", exact: true })).toHaveCount(0);
  for (const path of [LIST, `${LIST}/nova`, `${LIST}/${id}`]) {
    await open(outsider.page, path);
    await expect(outsider.page.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeVisible();
    await expect(outsider.page.getByText("Tratar as galinhas")).toHaveCount(0);
  }
  await checkAccessible(outsider.page);
  await outsider.page.context().close();

  const reader = await newMember(browser, world, ["routine:read"]);
  await open(reader.page, `${LIST}/${id}`);
  await expect(reader.page.getByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeVisible();
  await expect(reader.page.getByRole("button", { name: "Salvar" })).toHaveCount(0);
  for (const width of [1280, 1024, 390]) {
    await reader.page.setViewportSize({ width, height: 800 });
    await expect(reader.page.getByRole("listitem").filter({ hasText: "Ração" })).toBeVisible();
    expect(
      await reader.page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
      `page wider than the window at ${width} px`,
    ).toBeLessThanOrEqual(1);
  }
  await checkAccessible(reader.page);
  await reader.page.context().close();
});
