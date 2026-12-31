import { expect, test, type Page } from "@playwright/test";

import { waitForHydration } from "./support/hydration";
import { BACKEND_LOG } from "./support/real-backend";
import { api, checkAccessible, newMember, newWorld, picture, type World } from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");

const TEXT = "Goteira sobre os sacos";
const REFUSED = "Envie uma foto (JPG, PNG ou WEBP) ou um vídeo (MP4, MOV ou WEBM).";

type Observation = {
  id: string;
  attachments: { id: string; kind: "photo" | "video"; removed_at: string | null }[];
};

async function open(page: Page, path: string): Promise<void> {
  await page.goto(path);
  await waitForHydration(page);
}

async function atBothWidths(page: Page, name: string, check: () => Promise<void>): Promise<void> {
  for (const [width, height] of [[1280, 720], [390, 844]] as const) {
    await page.setViewportSize({ width, height });
    await check();
    await checkAccessible(page);
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth),
    ).toBeLessThanOrEqual(1);
    await picture(page, `${name}-${width}`);
  }
  await page.setViewportSize({ width: 1280, height: 720 });
}

async function photo(page: Page, name: string, width: number) {
  const buffer = await page.screenshot({ clip: { x: 0, y: 0, width, height: 200 } });
  return { name, mimeType: "image/png", buffer };
}

async function video(page: Page) {
  const base64 = await page.evaluate(async () => {
    const canvas = Object.assign(document.createElement("canvas"), { width: 64, height: 48 });
    const context = canvas.getContext("2d")!;
    const recorder = new MediaRecorder(canvas.captureStream(10), { mimeType: "video/webm" });
    const chunks: Blob[] = [];
    recorder.ondataavailable = (event) => chunks.push(event.data);
    const stopped = new Promise((resolve) => (recorder.onstop = resolve));
    recorder.start();
    for (let frame = 0; frame < 8; frame += 1) {
      context.fillStyle = frame % 2 ? "green" : "black";
      context.fillRect(0, 0, 64, 48);
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
    recorder.stop();
    await stopped;
    return btoa(String.fromCharCode(...new Uint8Array(await new Blob(chunks).arrayBuffer())));
  });
  return { name: "video.webm", mimeType: "video/webm", buffer: Buffer.from(base64, "base64") };
}

const loaded = (page: Page, name: string) =>
  expect
    .poll(() => page.getByRole("button", { name }).locator("img").evaluate((img: HTMLImageElement) => img.naturalWidth))
    .toBeGreaterThan(0);

async function todaysRun(world: World): Promise<string> {
  const area = await api<{ id: string }>(world, "post", "/areas", { name: "Animais" });
  const sector = await api<{ id: string }>(world, "post", "/sectors", {
    area_id: area.id,
    name: "Galinheiro",
    frequency_days: 1,
  });
  await api(world, "post", "/routines", {
    title: "Tratar as galinhas",
    area_id: area.id,
    sector_id: sector.id,
    responsibles: [{ kind: "member", id: world.userId }],
    recurrence: { kind: "daily" },
    items: [{ text: "Ração" }],
  });
  const runs = () => api<{ id: string }[]>(world, "get", "/routine-runs?per_page=1");
  await expect.poll(async () => (await runs()).length, { timeout: 30_000 }).toBe(1);
  return `/tarefas/execucoes/${(await runs())[0]!.id}`;
}

test("sends a photo and a video one by one, keeps a refused file apart and never sends a photo twice", async ({
  page,
  browser,
}) => {
  test.setTimeout(300_000);
  const world = await newWorld(page, "obsfotos");
  const runPath = await todaysRun(world);

  let sends = 0;
  let inFlight = 0;
  let together = 0;
  const isSend = (url: string, method: string) => method === "POST" && /\/observations\/[^/]+\/attachments$/.test(url);
  page.on("request", (request) => {
    if (!isSend(request.url(), request.method())) return;
    sends += 1;
    inFlight += 1;
    together = Math.max(together, inFlight);
  });
  const done = (request: { url(): string; method(): string }) => {
    if (isSend(request.url(), request.method())) inFlight -= 1;
  };
  page.on("requestfinished", done);
  page.on("requestfailed", done);

  await open(page, runPath);
  const first = await photo(page, "primeira.png", 320);
  const second = await photo(page, "segunda.png", 240);
  const clip = await video(page);
  await page.getByRole("link", { name: "Registrar observação", exact: true }).click();
  await page.getByRole("textbox", { name: "O que você viu ou fez" }).fill(TEXT);
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await page.getByLabel("Escolher arquivos").setInputFiles([
    first,
    { name: "estragado.mp4", mimeType: "video/mp4", buffer: Buffer.from("isto não é um vídeo") },
    clip,
  ]);
  await expect(page.getByText("Pronta", { exact: true })).toBeVisible();
  await expect(page.getByText("Pronto", { exact: true })).toHaveCount(2);
  await atBothWidths(page, "obs-01-formulario", async () => {
    await expect(page.getByText("Fotos: 1 de 10 · Vídeos: 2 de 3")).toBeVisible();
  });
  await page.getByRole("button", { name: "Registrar observação", exact: true }).click();

  await expect(page).toHaveURL(/\/tarefas\/observacoes\/[0-9a-f-]{36}$/, { timeout: 30_000 });
  const observationPath = new URL(page.url()).pathname;
  const id = observationPath.split("/").at(-1)!;
  const read = () => api<Observation>(world, "get", `/observations/${id}`);
  const kinds = async () =>
    (await read()).attachments.filter((file) => file.removed_at === null).map((file) => file.kind);
  await expect.poll(kinds, { timeout: 30_000 }).toEqual(["photo", "video"]);
  await expect(page.getByRole("heading", { level: 2, name: "Fotos e vídeos (2)" })).toBeVisible();
  await expect(page.getByRole("listitem").filter({ hasText: REFUSED }).first()).toBeVisible();
  expect({ sends, together }).toEqual({ sends: 3, together: 1 });
  await atBothWidths(page, "obs-02-enviados", async () => {
    await loaded(page, "Abrir foto 1 de 1");
    await expect(page.getByRole("button", { name: "Abrir vídeo 1 de 1" })).toBeVisible();
  });

  await page.getByRole("button", { name: "Abrir foto 1 de 1" }).click();
  const photoDialog = page.getByRole("dialog", { name: "Foto 1 de 1" });
  const whole = photoDialog.getByRole("img", { name: /^Foto 1 de 1 da observação de / });
  await expect.poll(() => whole.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBe(320);
  await atBothWidths(page, "obs-03-foto-aberta", async () => {
    await expect(whole).toBeVisible();
  });
  await page.keyboard.press("Escape");
  await expect(photoDialog).toHaveCount(0);

  await page.getByRole("button", { name: "Abrir vídeo 1 de 1" }).click();
  const videoDialog = page.getByRole("dialog", { name: "Vídeo 1 de 1" });
  await videoDialog.getByRole("button", { name: /^Tocar vídeo/ }).click();
  const player = videoDialog.locator("video");
  await expect
    .poll(() => player.evaluate((element: HTMLVideoElement) => element.ended || element.currentTime > 0), {
      timeout: 30_000,
    })
    .toBe(true);
  await expect(videoDialog.getByRole("button", { name: /^Baixar vídeo/ })).toBeVisible();
  await atBothWidths(page, "obs-04-video", async () => {
    await expect(player).toBeVisible();
  });
  await page.keyboard.press("Escape");
  await expect(videoDialog).toHaveCount(0);

  await page.evaluate(() => {
    const send = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.send = function (body?: Document | XMLHttpRequestBodyInit | null) {
      XMLHttpRequest.prototype.send = send;
      this.onload = () => this.onerror?.(new ProgressEvent("error"));
      send.call(this, body);
    };
  });
  await page.getByLabel("Escolher arquivos").setInputFiles([second]);
  const retry = page.getByRole("button", { name: "Tentar de novo o envio de Foto 2" });
  await expect(retry).toBeVisible({ timeout: 30_000 });
  await expect.poll(kinds).toEqual(["photo", "video", "photo"]);
  await checkAccessible(page);
  await picture(page, "obs-05-envio-interrompido");
  const sentBefore = sends;
  await retry.click();
  await expect(page.getByRole("heading", { level: 2, name: "Fotos e vídeos (3)" })).toBeVisible();
  await expect(retry).toHaveCount(0);
  expect(sends).toBe(sentBefore);
  expect(await kinds()).toEqual(["photo", "video", "photo"]);

  await page.getByRole("button", { name: "Ações da foto 2" }).click();
  await page.getByRole("menuitem", { name: "Remover foto" }).click();
  await page.getByRole("alertdialog", { name: "Remover esta foto?" }).getByRole("button", { name: "Remover" }).click();
  await expect(page.getByText("Foto removida.").first()).toBeVisible();
  await atBothWidths(page, "obs-06-removida", async () => {
    await expect(page.getByText(/^Foto removida por Pessoa de Teste em \d{2}\/\d{2}\/\d{4}\.$/)).toBeVisible();
    await expect(page.getByRole("heading", { level: 2, name: "Fotos e vídeos (2)" })).toBeVisible();
  });

  await open(page, "/tarefas/observacoes");
  await expect(page.getByRole("row").filter({ hasText: TEXT })).toContainText("2 fotos ou vídeos");
  await atBothWidths(page, "obs-07-lista", async () => {
    await expect(page.getByText(TEXT).filter({ visible: true }).first()).toBeVisible();
  });

  await open(page, runPath);
  const recorded = page.getByRole("list", { name: "Observações desta rotina" });
  await atBothWidths(page, "obs-08-execucao", async () => {
    await expect(recorded.getByText("Fotos e vídeos (2)")).toBeVisible();
    await recorded.getByRole("link", { name: /^Ver a observação/ }).scrollIntoViewIfNeeded();
    const thumbnail = recorded.locator("img").first();
    await expect.poll(() => thumbnail.evaluate((img: HTMLImageElement) => img.naturalWidth)).toBeGreaterThan(0);
  });

  const reader = await newMember(browser, world, ["observation:read", "task:read"]);
  await open(reader.page, observationPath);
  await atBothWidths(reader.page, "obs-09-sem-permissao", async () => {
    await loaded(reader.page, "Abrir foto 1 de 1");
    await expect(reader.page.getByLabel("Escolher arquivos")).toHaveCount(0);
  });
  await reader.page.getByRole("button", { name: "Ações da foto 1" }).click();
  await expect(reader.page.getByRole("menuitem", { name: "Abrir" })).toBeVisible();
  await expect(reader.page.getByRole("menuitem", { name: "Remover foto" })).toHaveCount(0);
  await reader.page.context().close();
});

test("asks before a chosen photo is lost, and not when going back a step", async ({ page }) => {
  test.setTimeout(150_000);
  const world = await newWorld(page, "obssair");
  const runPath = await todaysRun(world);
  await open(page, runPath);
  const chosen = await photo(page, "primeira.png", 320);
  await page.getByRole("link", { name: "Registrar observação", exact: true }).click();
  const text = page.getByRole("textbox", { name: "O que você viu ou fez" });
  await text.fill(TEXT);
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await page.getByLabel("Escolher arquivos").setInputFiles([chosen]);
  await expect(page.getByText("Pronta", { exact: true })).toBeVisible();

  const menuLink = page.getByRole("navigation", { name: "Menu principal" }).getByRole("link", { name: "Dashboard" });
  const question = page.getByRole("alertdialog", { name: "Sair sem registrar a observação?" });
  await menuLink.click();
  await atBothWidths(page, "obs-10-pergunta-ao-sair", async () => {
    await expect(question).toContainText(/s fotos e os vídeos que você escolheu serão perdidos\./);
  });
  await question.getByRole("button", { name: "Continuar editando" }).click();
  await expect(question).toHaveCount(0);
  await expect(page.getByText("Pronta", { exact: true })).toBeVisible();

  await page.getByRole("button", { name: "Voltar", exact: true }).click();
  await expect(text).toHaveValue(TEXT);
  await expect(question).toHaveCount(0);
  await page.getByRole("button", { name: "Continuar", exact: true }).click();
  await expect(page.getByText("Pronta", { exact: true })).toBeVisible();

  await menuLink.click();
  await question.getByRole("button", { name: "Sair desta tela" }).click();
  await expect(page).toHaveURL(/\/painel$/);
  expect(await api<unknown[]>(world, "get", "/observations")).toHaveLength(0);
});
