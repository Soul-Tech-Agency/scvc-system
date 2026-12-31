import { expect, test, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG } from "./support/real-backend";
import {
  api,
  checkAccessible,
  dayInBrasilia,
  newMember,
  newWorld,
  picture,
  type World,
} from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const ORIGIN = process.env.E2E_ORIGIN ?? "http://localhost:3100";

type Report = {
  areas: { name: string; sectors: { name: string; score: number }[] }[];
  not_visited: { sector: { name: string }; last_observed_on: string | null }[];
  routines: { title: string; status: string; unchecked_items: string[] }[];
};

const br = (day: string) => day.split("-").reverse().join("/");

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function loadedDay(page: Page, day: string): Promise<void> {
  await expect(page.getByRole("status").filter({ hasText: `Relatório de ${br(day)}` })).toHaveCount(1);
}

async function photosLoaded(page: Page): Promise<void> {
  for (const number of [1, 2]) {
    const photo = page.getByRole("button", { name: `Abrir foto ${number} de 2` });
    await photo.scrollIntoViewIfNeeded();
    const image = photo.locator("img");
    await expect.poll(() => image.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  }
}

async function atEveryWidthAndTheme(page: Page, name: string, check: () => Promise<void>): Promise<void> {
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
    for (const [width, height] of [[320, 720], [390, 844], [1280, 720]] as const) {
      await page.setViewportSize({ width, height });
      await check();
      await checkAccessible(page);
      expect
        .soft(
          await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
          `sideways scroll at ${width} px, ${colorScheme}`,
        )
        .toBeLessThanOrEqual(1);
      await picture(page, `${name}-${width}-${colorScheme}`);
    }
  }
  await page.emulateMedia({ colorScheme: "light" });
}

async function fullDay(world: World, page: Page) {
  const sectors: Record<string, string> = {};
  const areas: Record<string, string> = {};
  for (const [areaName, names] of [
    ["Armazém E2E", ["Galpão 1", "Galpão 2", "Moega"]],
    ["Pátio E2E", ["Balança", "Secador", "Portaria"]],
    ["Animais", ["Galinheiro", "Curral"]],
  ] as const) {
    const area = await api<{ id: string }>(world, "post", "/areas", { name: areaName });
    areas[areaName] = area.id;
    for (const name of names) {
      const sector = await api<{ id: string }>(world, "post", "/sectors", { area_id: area.id, name, frequency_days: 1 });
      sectors[name] = sector.id;
    }
  }

  const me = [{ kind: "member", id: world.userId }];
  const observe = (sector: string, situation: string, text: string, more: object = {}) =>
    api<{ id: string }>(world, "post", "/observations", { sector_id: sectors[sector], situation, text, ...more });
  await observe("Galpão 1", "moderate", "Goteira sobre os sacos", {
    point: "Telhado",
    action: { title: "Fixar o telhado", responsibles: me },
  });
  await observe("Galpão 1", "minor", "Calha com folhas", { point: "Telhado" });
  const photographed = await observe("Galpão 2", "ok", "Piso limpo e sacos alinhados");
  await observe("Balança", "severe", "Cabo elétrico exposto", {
    action: { title: "Isolar o cabo", responsibles: me },
  });
  await observe("Secador", "minor", "Ferramentas fora do lugar");
  await observe("Galinheiro", "done", "Bebedouros lavados");
  await observe("Moega", "ok", "Grelha limpa", { date: dayInBrasilia(-1) });

  for (const [name, width] of [["primeira.png", 320], ["segunda.png", 240]] as const) {
    const buffer = await page.screenshot({ clip: { x: 0, y: 0, width, height: 200 } });
    const sent = await world.request.post(`${API_URL}/observations/${photographed.id}/attachments`, {
      headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
      multipart: { file: { name, mimeType: "image/png", buffer } },
    });
    expect(sent.status(), await sent.text()).toBe(201);
  }

  for (const [title, items] of [
    ["Tratar as galinhas", ["Ração"]],
    ["Limpar a moega", ["Retirar o pó", "Varrer o piso"]],
    ["Fechar o portão", ["Passar o cadeado"]],
  ] as const) {
    await api(world, "post", "/routines", {
      title,
      area_id: areas["Animais"],
      responsibles: me,
      recurrence: { kind: "daily" },
      items: items.map((text) => ({ text })),
    });
  }
  const list = () => api<{ id: string; title: string }[]>(world, "get", "/routine-runs?per_page=100");
  await expect.poll(async () => (await list()).length, { timeout: 30_000 }).toBe(3);
  const runs = await list();
  for (const title of ["Tratar as galinhas", "Limpar a moega"]) {
    const id = runs.find((run) => run.title === title)!.id;
    const { items } = await api<{ items: { item_id: string }[] }>(world, "get", `/routine-runs/${id}`);
    await api(
      world,
      "post",
      `/routine-runs/${id}/conclude`,
      { checked_item_ids: items.slice(0, 1).map((item) => item.item_id) },
      200,
    );
  }
}

test("shows the day's report as the server answers it, by day, with its photos, to who only reads observations", async ({
  page,
  browser,
}) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "relatorio");
  const today = dayInBrasilia();
  const yesterday = dayInBrasilia(-1);
  const tomorrow = dayInBrasilia(1);
  const quiet = dayInBrasilia(-5);
  await open(page, "/");
  await fullDay(world, page);

  await open(page, "/tarefas/relatorio");
  await loadedDay(page, today);
  const visited = page.getByRole("region", { name: "Setores visitados" });
  const toVisit = page.getByRole("region", { name: "Falta visitar (3)" });
  const routines = page.getByRole("region", { name: "Rotinas" });

  const answer = await api<Report>(world, "get", `/daily-reports/${today}`);
  const answered = answer.areas.flatMap((area) => area.sectors);
  expect(answered.map((sector) => sector.name).sort()).toEqual(
    ["Balança", "Galinheiro", "Galpão 1", "Galpão 2", "Secador"],
  );
  expect(answer.not_visited.map((item) => item.sector.name).sort()).toEqual(["Curral", "Moega", "Portaria"]);
  expect(answer.routines.map((run) => run.title).sort()).toEqual(["Fechar o portão", "Limpar a moega"]);

  await expect(page.getByText("Vistoria feita por Pessoa de Teste.")).toBeVisible();
  await expect(
    page.getByText("5 setores visitados · 3 faltam visitar · 1 rotina pendente", { exact: true }),
  ).toBeVisible();
  for (const area of answer.areas) {
    await expect(visited.getByRole("heading", { level: 3, name: area.name })).toBeVisible();
  }
  await expect(visited.getByRole("heading", { level: 4 })).toHaveCount(answered.length);
  for (const sector of answered) {
    const header = visited
      .locator("div")
      .filter({ has: page.getByRole("heading", { level: 4, name: sector.name, exact: true }) })
      .last();
    await expect(header).toContainText(`Nota ${sector.score.toFixed(1).replace(".", ",")} de 5`);
  }
  expect(Object.fromEntries(answered.map((sector) => [sector.name, sector.score]))).toEqual({
    "Galpão 1": 3.5,
    "Galpão 2": 5,
    "Balança": 3,
    "Secador": 4.5,
    "Galinheiro": 5,
  });
  await expect(visited.getByRole("list", { name: "Telhado" }).getByRole("listitem")).toHaveCount(2);
  await expect(visited.getByRole("link", { name: /^Abriu a tarefa nº \d+ · / })).toHaveCount(2);

  await expect(toVisit.getByRole("row", { name: /Moega/ })).toContainText(br(yesterday));
  await expect(toVisit.getByRole("row", { name: /Portaria/ })).toContainText("Nunca visitado");
  await expect(toVisit.getByRole("row", { name: /Curral/ })).toContainText("Nunca visitado");

  await expect(routines.getByRole("list", { name: "Pendentes (1)" })).toContainText("Fechar o portão · Pessoa de Teste");
  await expect(routines.getByRole("list", { name: "Feitas com itens sem marcar (1)" })).toContainText(
    "Limpar a moega: Varrer o piso",
  );
  await expect(routines.getByText("Tratar as galinhas")).toHaveCount(0);

  await atEveryWidthAndTheme(page, "relatorio-01-dia-cheio", async () => {
    await photosLoaded(page);
    await expect(toVisit.getByRole("row", { name: /Portaria/ })).toBeVisible();
  });

  const opener = page.getByRole("button", { name: "Abrir foto 1 de 2" });
  await opener.focus();
  await page.keyboard.press("Enter");
  const viewer = page.getByRole("dialog");
  await expect(viewer).toHaveAccessibleName("Foto 1 de 2");
  await page.keyboard.press("ArrowRight");
  await expect(viewer).toHaveAccessibleName("Foto 2 de 2");
  await page.keyboard.press("ArrowRight");
  await expect(viewer).toHaveAccessibleName("Foto 2 de 2");
  await expect(viewer.getByRole("button", { name: "Próxima foto" })).toBeDisabled();
  await page.keyboard.press("ArrowLeft");
  await expect(viewer).toHaveAccessibleName("Foto 1 de 2");
  await page.keyboard.press("ArrowLeft");
  await expect(viewer).toHaveAccessibleName("Foto 1 de 2");
  await expect(viewer.getByRole("button", { name: "Foto anterior" })).toBeDisabled();
  await expect
    .poll(() => viewer.getByRole("img").evaluate((img: HTMLImageElement) => img.naturalWidth))
    .toBeGreaterThan(0);
  await atEveryWidthAndTheme(page, "relatorio-02-foto", async () => {
    await expect(viewer.getByRole("button", { name: "Fechar" })).toBeVisible();
  });
  await viewer.getByRole("button", { name: "Fechar" }).click();
  await expect(viewer).toHaveCount(0);
  await expect(opener).toBeFocused();

  await page.getByRole("button", { name: "Dia anterior" }).click();
  await expect(page).toHaveURL(new RegExp(`dia=${yesterday}$`));
  await loadedDay(page, yesterday);
  await page.getByRole("button", { name: "Hoje", exact: true }).click();
  await expect(page).toHaveURL(/\/tarefas\/relatorio$/);
  await loadedDay(page, today);

  await open(page, `/tarefas/relatorio?dia=${yesterday}`);
  await loadedDay(page, yesterday);
  await expect(visited.getByRole("heading", { level: 4 })).toHaveText(["Moega"]);
  await expect(visited.getByText(new RegExp(`registrada em ${br(today)} às \\d{2}:\\d{2}`))).toBeVisible();
  await expect(routines.getByText("Nenhuma rotina ficou pendente.")).toBeVisible();

  await open(page, `/tarefas/relatorio?dia=${quiet}`);
  await loadedDay(page, quiet);
  await expect(page.getByText("Ninguém registrou vistoria neste dia.")).toBeVisible();
  await expect(page.getByText("Nenhum setor visitado · nenhum setor falta · nenhuma rotina não feita")).toBeVisible();
  await expect(visited.getByText("Nenhuma vistoria registrada neste dia.")).toBeVisible();
  await expect(page.getByText("Nenhum setor ficou sem visita.")).toBeVisible();
  await expect(routines.getByText("Nenhuma rotina ficou pendente.")).toBeVisible();
  await checkAccessible(page);
  await picture(page, "relatorio-03-dia-vazio");

  let askedFuture = false;
  page.on("request", (request) => {
    if (request.url().includes(`/daily-reports/${tomorrow}`)) askedFuture = true;
  });
  await open(page, `/tarefas/relatorio?dia=${tomorrow}`);
  await loadedDay(page, today);
  await expect(page.getByRole("button", { name: "Próximo dia" })).toBeDisabled();
  await page.getByRole("textbox", { name: "Dia do relatório" }).fill(br(tomorrow));
  await expect(page.getByText("A data não pode ser no futuro.")).toBeVisible();
  await loadedDay(page, today);
  await checkAccessible(page);
  await picture(page, "relatorio-04-dia-futuro");
  expect(askedFuture).toBe(false);

  const reader = await newMember(browser, world, ["observation:read"]);
  const phone = reader.page;
  await phone.setViewportSize({ width: 390, height: 844 });
  await open(phone, "/");
  await phone.getByRole("navigation", { name: "Atalhos" }).getByRole("link", { name: "Relatório do dia" }).click();
  await expect(phone).toHaveURL(/\/tarefas\/relatorio$/);
  await loadedDay(phone, today);
  await expect(phone.getByText(/^Abriu a tarefa nº \d+ · /)).toHaveCount(2);
  const links = phone.getByRole("main").getByRole("link");
  const hrefs = await links.evaluateAll((all) => all.map((link) => link.getAttribute("href")!));
  expect(hrefs).toHaveLength(6);
  for (const href of hrefs) expect(href).toMatch(/^\/tarefas\/observacoes\/[0-9a-f-]{36}$/);
  await checkAccessible(phone);
  await picture(phone, "relatorio-05-so-leitura-390");
  await links.first().click();
  await expect(phone).toHaveURL(/\/tarefas\/observacoes\/[0-9a-f-]{36}$/);
  await expect(phone.getByRole("heading", { level: 1 })).toBeVisible();
  await expect(phone.getByRole("heading", { name: "Sem permissão para ver esta página" })).toHaveCount(0);
  await expect(phone.getByRole("link", { name: /^(Na tarefa|Na rotina|Abriu a tarefa)/ })).toHaveCount(0);
  await phone.context().close();
});

test("walks the round as the server has it, returns from the form and lands who only records on it", async ({
  page,
  browser,
}) => {
  test.setTimeout(180_000);
  const world = await newWorld(page, "vistoria");
  const today = dayInBrasilia();
  const ids: Record<string, string> = {};
  for (const [areaName, sectors] of [
    ["Animais", [["Curral", 7], ["Galinheiro", 1]]],
    ["Armazém E2E", [["Galpão 1", 1], ["Moega", 7]]],
  ] as const) {
    const area = await api<{ id: string }>(world, "post", "/areas", { name: areaName });
    for (const [name, days] of sectors) {
      const sector = await api<{ id: string }>(world, "post", "/sectors", {
        area_id: area.id,
        name,
        frequency_days: days,
        ...(name === "Galinheiro" ? { what_to_look_at: "Água e ração" } : {}),
      });
      ids[name] = sector.id;
    }
  }
  await api(world, "post", "/observations", {
    sector_id: ids["Moega"],
    situation: "ok",
    text: "Grelha limpa",
    date: dayInBrasilia(-1),
  });

  const sectors = await api<{ name: string }[]>(world, "get", "/sectors?per_page=100");
  const report = () => api<Report>(world, "get", `/daily-reports/${today}`);
  const recorded = async () => (await api<unknown[]>(world, "get", "/observations?per_page=100")).length;
  const missing = (await report()).not_visited.map((item) => item.sector.name).sort();
  expect(sectors.map((sector) => sector.name)).toEqual(["Curral", "Galinheiro", "Galpão 1", "Moega"]);
  expect(missing).toEqual(["Curral", "Galinheiro", "Galpão 1"]);

  const shown = (text: string) => page.getByText(text, { exact: true }).filter({ visible: true });
  const names = page.getByRole("heading", { level: 3 });
  const title = (name: string) => page.getByRole("heading", { level: 3, name, exact: true });
  const card = (name: string) => page.getByRole("listitem").filter({ has: title(name) });
  const tab = (name: string) => page.getByRole("tab", { name, exact: true });
  const onRound = (query: string) => expect(page).toHaveURL(new RegExp(`/tarefas/vistoria\\?${query}$`));

  async function fill(text: string): Promise<void> {
    await shown("OK").click();
    await page.getByRole("textbox", { name: "O que você viu ou fez" }).fill(text);
    await page.getByRole("button", { name: "Continuar", exact: true }).click();
  }
  const save = () => page.getByRole("button", { name: "Registrar observação", exact: true }).click();
  const start = (action: string, name: string) => page.getByRole("link", { name: `${action} em ${name}` }).click();
  const cancel = () => page.getByRole("button", { name: "Cancelar", exact: true }).click();

  await open(page, "/tarefas/vistoria");
  await expect(shown("Faltam 3 setores · nenhum visitado")).toBeVisible();
  await expect(tab("Faltam, 3")).toHaveAttribute("aria-selected", "true");
  await expect(names).toHaveText(missing);
  await expect(card("Curral")).toContainText("Sem responsável · a cada 7 dias");
  await expect(card("Curral")).toContainText("Nunca visitado");
  await page.getByRole("button", { name: "O que olhar em Galinheiro" }).click();
  await expect(card("Galinheiro")).toContainText("Água e ração");
  await tab("Todos, 4").click();
  await expect(names).toHaveText(sectors.map((sector) => sector.name));
  await expect(card("Moega")).toContainText("Não precisa hoje");
  await tab("Faltam, 3").click();
  await expect(names).toHaveText(missing);
  await atEveryWidthAndTheme(page, "vistoria-01-faltam", async () => {
    await expect(title("Curral")).toBeVisible();
  });

  await start("Registrar observação", "Curral");
  await fill("Cocho cheio");
  await save();
  await onRound(`setor=${ids["Curral"]}`);
  await expect(shown("Faltam 2 setores · 1 visitado")).toBeVisible();
  await expect(tab("Faltam, 2")).toHaveAttribute("aria-selected", "true");
  await expect(names).toHaveText(["Galinheiro", "Galpão 1"]);
  await expect(title("Galinheiro")).toBeFocused();
  await expect(page.getByRole("status").filter({ hasText: "Curral visitado. Faltam 2 setores." })).toHaveCount(1);
  expect((await report()).not_visited.map((item) => item.sector.name).sort()).toEqual(["Galinheiro", "Galpão 1"]);

  await tab("Todos, 4").click();
  await expect(card("Curral")).toContainText("Visitado hoje");
  await expect(card("Curral")).toContainText("1 observação · Nota 5,0 de 5");
  await atEveryWidthAndTheme(page, "vistoria-02-todos", async () => {
    await expect(title("Curral")).toBeVisible();
  });
  const before = await recorded();
  await start("Registrar outra observação", "Curral");
  await cancel();
  await onRound(`setor=${ids["Curral"]}&ver=todos`);
  await expect(tab("Todos, 4")).toHaveAttribute("aria-selected", "true");
  await expect(title("Curral")).toBeFocused();
  await start("Registrar outra observação", "Curral");
  await cancel();
  await onRound(`setor=${ids["Curral"]}&ver=todos`);
  await expect(shown("Faltam 2 setores · 1 visitado")).toBeVisible();
  await expect.soft(title("Curral"), "focus on a second return to the same address").toBeFocused();
  expect(await recorded()).toBe(before);

  await tab("Faltam, 2").click();
  await start("Registrar observação", "Galinheiro");
  await fill("Tela rasgada");
  const buffer = await page.screenshot({ clip: { x: 0, y: 0, width: 320, height: 200 } });
  await page.getByLabel("Escolher arquivos").setInputFiles([{ name: "tela.png", mimeType: "image/png", buffer }]);
  await expect(shown("Pronta")).toBeVisible();
  await save();
  await expect(page).toHaveURL(new RegExp(`/tarefas/observacoes/[0-9a-f-]{36}\\?setor=${ids["Galinheiro"]}$`), {
    timeout: 30_000,
  });
  await expect(page.getByRole("heading", { level: 2, name: "Fotos e vídeos (1)" })).toBeVisible({ timeout: 30_000 });

  const member = await newMember(browser, world, ["observation:create"]);
  const phone = member.page;
  await open(phone, "/");
  await expect(phone).toHaveURL(/\/tarefas\/vistoria$/);
  await expect(phone.getByRole("heading", { level: 3 })).toHaveText(sectors.map((sector) => sector.name));
  await expect(phone.getByRole("note")).toHaveText(
    "Você não vê o que já foi registrado hoje. Registre em cada setor por onde passar.",
  );
  await expect(phone.getByText("Setores: 4", { exact: true })).toBeVisible();
  await expect(phone.getByRole("tab")).toHaveCount(0);
  await expect(phone.getByText(/Nota \d|Visitado hoje|Falta visitar|Nunca visitado/)).toHaveCount(0);
  await expect(phone.getByRole("link", { name: "Ver o relatório do dia" })).toHaveCount(0);
  await expect(phone.getByRole("link", { name: "Registrar observação em Curral" })).toBeVisible();
  await atEveryWidthAndTheme(phone, "vistoria-03-so-registra", async () => {
    await expect(phone.getByRole("heading", { level: 3, name: "Curral", exact: true })).toBeVisible();
  });
  await phone.context().close();

  await open(page, "/tarefas/vistoria");
  await expect(names).toHaveText(["Galpão 1"]);
  await start("Registrar observação", "Galpão 1");
  await fill("Piso varrido");
  await save();
  await onRound(`setor=${ids["Galpão 1"]}`);
  await expect(shown("Nenhum setor falta · 3 visitados")).toBeVisible();
  await expect(tab("Todos, 4")).toHaveAttribute("aria-selected", "true");
  await expect(title("Galpão 1")).toBeFocused();
  await expect(page.getByRole("status").filter({ hasText: "Galpão 1 visitado. Nenhum setor falta." })).toHaveCount(1);
  await expect(page.getByRole("note")).toHaveText("Todos os setores que pedem visita hoje já foram visitados.");
  expect((await report()).not_visited).toEqual([]);
  await atEveryWidthAndTheme(page, "vistoria-04-nada-falta", async () => {
    await expect(title("Galpão 1")).toBeVisible();
  });
  await tab("Faltam, 0").click();
  await expect(names).toHaveCount(0);
});
