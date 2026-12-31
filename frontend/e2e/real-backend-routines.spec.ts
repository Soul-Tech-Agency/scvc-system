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

const LIST = "/tarefas/rotinas";
const ITEMS = [{ text: "Ração" }, { text: "Água" }];

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function todaysRun(world: World): Promise<string> {
  const [run] = await api<{ id: string }[]>(world, "get", "/routine-runs?per_page=1");
  return `/tarefas/execucoes/${run!.id}`;
}

async function memberId(world: World): Promise<string> {
  const people = await api<{ id: string; name: string }[]>(world, "get", "/tasks/people");
  return people.find((person) => person.name === "Membro E2E")!.id;
}

async function pictures(page: Page, desktop: string, phone: string): Promise<void> {
  for (const [width, name] of [
    [390, phone],
    [1280, desktop],
  ] as const) {
    await page.setViewportSize({ width, height: 800 });
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
      `page wider than the window at ${width} px`,
    ).toBeLessThanOrEqual(1);
    await picture(page, name);
  }
}

async function conclude(page: Page): Promise<void> {
  await page.getByRole("button", { name: "Concluir rotina", exact: true }).click();
  await page.getByRole("alertdialog").getByRole("button", { name: "Concluir rotina", exact: true }).click();
}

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

test("registers a daily routine that the member marks and concludes in Hoje, keeping the marks on reload", async ({
  page,
  browser,
}) => {
  test.setTimeout(150_000);
  const { world, areaId } = await routineWorld(page, "rotinanova");
  await api(world, "post", "/sectors", { area_id: areaId, name: "Galpão", frequency_days: 7 });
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
  await page.getByRole("combobox", { name: /^Setor/ }).click();
  await page.getByRole("option", { name: /Galpão/ }).click();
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
  const phone = member.page;
  await open(phone, "/tarefas/hoje");
  await expect(phone.getByRole("heading", { name: "Rotinas de hoje" })).toBeVisible();
  await expect(phone.getByRole("link", { name: "Tratar as galinhas", exact: true })).toBeVisible();
  await checkAccessible(phone);
  await pictures(phone, "g15-01-hoje-1280", "g15-02-hoje-390");
  await phone.getByRole("link", { name: "Tratar as galinhas", exact: true }).click();
  await phone.getByRole("checkbox", { name: "Ração" }).check();
  await phone.reload();
  await waitForHydration(phone);
  await expect(phone.getByRole("checkbox", { name: "Ração" })).toBeChecked();
  await expect(phone.getByRole("checkbox", { name: "Água" })).not.toBeChecked();
  await expect(phone.getByText("1 de 2 marcados")).toBeVisible();

  const runUrl = phone.url();
  await phone.getByRole("link", { name: "Registrar observação", exact: true }).click();
  await expect(phone.getByRole("radio", { name: "Feito" })).toBeChecked();
  await expect(phone.getByRole("combobox", { name: "Setor" })).toContainText("Galpão");
  await phone.getByRole("textbox", { name: "O que você viu ou fez" }).fill("Ovos recolhidos");
  await phone.getByRole("button", { name: "Continuar", exact: true }).click();
  await phone.getByRole("button", { name: "Registrar observação", exact: true }).click();
  await expect(phone).toHaveURL(runUrl);
  await expect(phone.getByRole("checkbox", { name: "Ração" })).toBeChecked();
  const recorded = phone.getByRole("list", { name: "Observações desta rotina" }).getByRole("listitem");
  await expect(recorded).toContainText("Ovos recolhidos");
  await expect(recorded).toContainText("Feito");
  await expect(recorded).toContainText("Galpão");
  await phone.setViewportSize({ width: 390, height: 800 });
  expect(
    await phone.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
    "page wider than the window at 390 px",
  ).toBeLessThanOrEqual(1);
  await checkAccessible(phone);
  await picture(phone, "g15-09-execucao-observacao-390");
  await phone.setViewportSize({ width: 1280, height: 800 });
  await recorded.getByRole("link", { name: /^Ver a observação de / }).click();
  await phone.getByRole("link", { name: /^Rotina Tratar as galinhas, \d{2}\/\d{2}\/\d{4}$/ }).click();
  await expect(phone).toHaveURL(runUrl);
  await expect(phone.getByRole("checkbox", { name: "Ração" })).toBeChecked();

  await phone.getByRole("button", { name: "Concluir rotina", exact: true }).click();
  const question = phone.getByRole("alertdialog", { name: "Concluir a rotina Tratar as galinhas?" });
  await expect(question).toContainText("1 item ficou sem marcar.");
  await expect(question.getByRole("list", { name: "Itens sem marcar" }).getByRole("listitem")).toHaveText(["Água"]);
  await checkAccessible(phone);
  await question.getByRole("button", { name: "Concluir rotina", exact: true }).click();
  await expect(phone.getByText("Rotina concluída.").first()).toBeVisible();
  const concluded = /^Concluída por Membro E2E em \d{2}\/\d{2}\/\d{4} às \d{2}:\d{2}\.$/;
  await expect(phone.getByText(concluded)).toBeVisible();
  const items = phone.getByRole("list", { name: "Itens" }).getByRole("listitem");
  await expect(items.filter({ hasText: "Ração" })).toContainText("Marcado");
  await expect(items.filter({ hasText: "Água" })).toContainText("Não marcado");
  await checkAccessible(phone);
  await pictures(phone, "g15-03-execucao-1280", "g15-04-execucao-390");

  await open(page, new URL(phone.url()).pathname);
  await expect(page.getByText(concluded)).toBeVisible();
  await expect(
    page.getByRole("list", { name: "Itens" }).getByRole("listitem").filter({ hasText: "Água" }),
  ).toContainText("Não marcado");
  await phone.context().close();

  await open(page, "/tarefas/observacoes");
  await page.getByRole("combobox", { name: /^Registrada em/ }).click();
  await page.getByRole("option", { name: "Rotina", exact: true }).click();
  await expect(page.getByRole("combobox", { name: "Registrada em: Rotina" })).toBeVisible();
  await expect(page.getByRole("row").filter({ hasText: "Ovos recolhidos" })).toBeVisible();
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
  const routines = await api<{ area: { id: string } }[]>(world, "get", "/routines");
  expect(routines.map((routine) => routine.area.id)).toEqual([areaId]);
  await open(page, "/tarefas/hoje");
  await expect(page.getByText("Nada para você hoje")).toBeVisible();
});

test("keeps today's run as it was after the routine changes, and says so before saving", async ({ page }) => {
  const { world, areaId } = await routineWorld(page, "rotinamuda");
  const id = await daily(world, areaId, world.userId);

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
  await open(page, "/tarefas/hoje");
  await page.getByRole("link", { name: "Tratar as galinhas", exact: true }).click();
  await expect(page.getByRole("checkbox", { name: "Ração" })).toBeVisible();
  await expect(page.getByRole("checkbox", { name: "Milho" })).toHaveCount(0);
});

test("removes a concluded routine from the list and keeps its run readable", async ({ page }) => {
  const { world, areaId } = await routineWorld(page, "rotinaremove");
  const id = await daily(world, areaId, world.userId);
  const run = await todaysRun(world);
  await open(page, run);
  await page.getByRole("checkbox", { name: "Ração" }).check();
  await conclude(page);
  await expect(page.getByText(/^Concluída por /)).toBeVisible();

  await open(page, LIST);
  await page.getByRole("button", { name: "Ações da rotina Tratar as galinhas" }).click();
  await page.getByRole("menuitem", { name: "Remover", exact: true }).click();
  const confirm = page.getByRole("alertdialog", { name: "Remover a rotina Tratar as galinhas?" });
  await checkAccessible(page);
  await confirm.getByRole("button", { name: "Remover", exact: true }).click();
  await expect(page.getByText("Rotina removida.").first()).toBeVisible();
  await expect(page.getByRole("link", { name: "Tratar as galinhas" })).toHaveCount(0);
  await picture(page, "rot-03-removida");
  await open(page, run);
  await expect(page.getByRole("heading", { level: 1, name: "Tratar as galinhas" })).toBeVisible();
  await expect(page.getByText(/^Concluída por /)).toBeVisible();
  await expect(
    page.getByRole("list", { name: "Itens" }).getByRole("listitem").filter({ hasText: "Água" }),
  ).toContainText("Não marcado");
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

  const reader = await newMember(browser, world, ["routine:read", "observation:read"]);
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
  await open(reader.page, await todaysRun(world));
  await expect(reader.page.getByRole("list", { name: "Itens" }).getByRole("listitem")).toHaveText(["Ração", "Água"]);
  await expect(reader.page.getByRole("button", { name: "Concluir rotina" })).toHaveCount(0);
  await expect(reader.page.getByRole("checkbox")).toHaveCount(0);
  await expect(reader.page.getByRole("heading", { name: "Observações desta rotina" })).toBeVisible();
  await expect(reader.page.getByText("Nenhuma ainda.")).toBeVisible();
  await expect(reader.page.getByRole("link", { name: "Registrar observação" })).toHaveCount(0);
  await reader.page.context().close();
});

test("takes an employee without permission from Início to Hoje to conclude his own routine", async ({
  page,
  browser,
}) => {
  test.setTimeout(150_000);
  const { world, areaId } = await routineWorld(page, "rotinaempregado");
  const member = await newMember(browser, world, []);
  const partner = await newPartner(world, "Ajudante Inventado", "employee");
  await api(world, "post", "/employees", {
    partner_id: partner.id,
    kind: "day_laborer",
    job_title: "Tratador",
    admitted_on: `${monthsAgo(1)}-01`,
    user_id: await memberId(world),
  });
  await api(world, "post", "/routines", {
    title: "Tratar as galinhas",
    area_id: areaId,
    responsibles: [{ kind: "employee", id: partner.id }],
    recurrence: { kind: "daily" },
    items: ITEMS,
  });

  const phone = member.page;
  await phone.setViewportSize({ width: 390, height: 800 });
  await open(phone, "/");
  await phone.getByRole("link", { name: "Minhas tarefas de hoje" }).click();
  await phone.getByRole("link", { name: "Tratar as galinhas", exact: true }).click();
  await phone.getByRole("checkbox", { name: "Ração" }).check();
  await phone.getByRole("checkbox", { name: "Água" }).check();
  await phone.getByRole("button", { name: "Concluir rotina", exact: true }).click();
  const question = phone.getByRole("alertdialog");
  await expect(question).toContainText("Todos os itens foram marcados.");
  await question.getByRole("button", { name: "Concluir rotina", exact: true }).click();
  await expect(phone.getByText(/^Concluída por /)).toBeVisible();
  await expect(phone.getByText("Feita", { exact: true })).toBeVisible();
  await checkAccessible(phone);
  await phone.context().close();
});

test("shows what was marked and not recorded when somebody else concluded in the meantime", async ({
  page,
  browser,
}) => {
  test.setTimeout(150_000);
  const { world, areaId } = await routineWorld(page, "rotinaoutro");
  const member = await newMember(browser, world, ["task:read"]);
  await daily(world, areaId, await memberId(world));
  const run = await todaysRun(world);
  const phone = member.page;
  await open(phone, run);
  await phone.getByRole("checkbox", { name: "Ração" }).check();
  await api(world, "post", `${run.replace("/tarefas/execucoes", "/routine-runs")}/conclude`, { checked_item_ids: [] }, 200);

  await conclude(phone);
  const warning = phone.getByRole("alert").filter({ hasText: "Você marcou e não ficou registrado:" });
  await expect(warning.getByRole("listitem")).toHaveText(["Ração"]);
  await expect(phone.getByText(/^Concluída por /)).toBeVisible();
  await expect(phone.getByRole("button", { name: "Concluir rotina" })).toHaveCount(0);
  await checkAccessible(phone);
  await warning.getByRole("button", { name: "Entendi" }).click();
  await expect(warning).toHaveCount(0);
  await phone.context().close();
});

test("lets the owner conclude from Ver execuções the routine of somebody without access", async ({ page }) => {
  test.setTimeout(120_000);
  const { world, areaId } = await routineWorld(page, "rotinaexecucoes");
  const partner = await newPartner(world, "Ajudante Inventado", "employee");
  await api(world, "post", "/employees", {
    partner_id: partner.id,
    kind: "day_laborer",
    job_title: "Tratador",
    admitted_on: `${monthsAgo(1)}-01`,
  });
  await api(world, "post", "/routines", {
    title: "Tratar as galinhas",
    area_id: areaId,
    responsibles: [{ kind: "employee", id: partner.id }],
    recurrence: { kind: "daily" },
    items: ITEMS,
  });
  const people = await api<{ id: string; name: string }[]>(world, "get", "/tasks/people");
  const owner = people.find((person) => person.id === world.userId)!.name;
  const day = dayInBrasilia().split("-").reverse().join("/");
  const row = page.getByRole("row").filter({ hasText: "Tratar as galinhas" });
  const situation = async (option: string) => {
    await page.getByRole("combobox", { name: /^Situação/ }).click();
    await page.getByRole("option", { name: option, exact: true }).click();
  };

  await open(page, LIST);
  await page.getByRole("button", { name: "Ações da rotina Tratar as galinhas" }).click();
  await page.getByRole("menuitem", { name: "Ver execuções", exact: true }).click();
  await expect(row).toContainText("Pendente");
  await page.getByRole("link", { name: `Execução de ${day}: Tratar as galinhas` }).click();
  await page.getByRole("checkbox", { name: "Ração" }).check();
  await conclude(page);
  await expect(page.getByText(/^Concluída por /)).toBeVisible();
  await page.getByRole("link", { name: "Execuções", exact: true }).click();

  await expect(row).toContainText("Feita");
  await expect(row).toContainText("1 (Água)");
  await expect(row).toContainText(owner);
  await situation("Não feita");
  await expect(page.getByText(/^Nenhuma execução corresponde aos filtros\./)).toBeVisible();
  await situation("Feita");
  await expect(row).toContainText("1 (Água)");
  await checkAccessible(page);
  await pictures(page, "g15-07-execucoes-1280", "g15-08-execucoes-390");
});
