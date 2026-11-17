import { existsSync, readdirSync, rmSync } from "node:fs";
import type { Server } from "node:http";

import type { Page } from "@playwright/test";

const HARNESS_PATH = "/__interactive-page";
const HEAD_SOURCE_PATH = "/rota-que-nao-existe";

type ViteServer = {
  listen: () => Promise<unknown>;
  close: () => Promise<void>;
  resolvedUrls: { local: string[] } | null;
  httpServer: Server | null;
};

let server: Promise<ViteServer> | null = null;

const CACHE_ROOT = `${process.cwd()}/node_modules/.cache`;
const CACHE_PREFIX = "e2e-vite-";

function cacheDir(): string {
  return `${CACHE_ROOT}/${CACHE_PREFIX}${process.pid}`;
}

function isRunning(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

function removeCachesOfEndedWorkers(): void {
  if (!existsSync(CACHE_ROOT)) return;
  for (const entry of readdirSync(CACHE_ROOT)) {
    if (!entry.startsWith(CACHE_PREFIX)) continue;
    const pid = Number(entry.slice(CACHE_PREFIX.length));
    if (Number.isInteger(pid) && !isRunning(pid)) {
      rmSync(`${CACHE_ROOT}/${entry}`, { recursive: true, force: true });
    }
  }
}

async function startServer(): Promise<ViteServer> {
  removeCachesOfEndedWorkers();
  process.once("exit", () => rmSync(cacheDir(), { recursive: true, force: true }));
  const { createViteServer } = await import("vitest/node");
  const instance = await createViteServer({
    configFile: false,
    logLevel: "error",
    root: process.cwd(),
    cacheDir: cacheDir(),
    appType: "custom",
    resolve: { tsconfigPaths: true },
    optimizeDeps: { entries: ["e2e/fixtures/*.fixture.tsx"] },
    server: { host: "localhost", port: 0, hmr: false, watch: null },
  });
  const running = instance as unknown as ViteServer;
  if (running.httpServer) running.httpServer.keepAliveTimeout = 0;
  await running.listen();
  return running;
}

function originOf(running: ViteServer): string {
  return running.resolvedUrls?.local[0]?.replace(/\/$/, "") ?? "";
}

export async function startInteractiveServer(...fixtures: string[]): Promise<void> {
  server ??= startServer();
  const running = await server;
  const origin = originOf(running);
  for (const fixture of fixtures) {
    await fetch(`${origin}/e2e/fixtures/${fixture}.fixture.tsx`);
  }
}

export async function openInteractivePage(
  page: Page,
  fixture: string,
  { search = "", serverHtml = "" }: { search?: string; serverHtml?: string } = {},
): Promise<void> {
  await startInteractiveServer();
  const origin = originOf(await (server as Promise<ViteServer>));
  const source = await (await page.request.get(HEAD_SOURCE_PATH)).text();
  const head = (/<head>([\s\S]*?)<\/head>/.exec(source)?.[1] ?? "")
    .replace(/<script[\s\S]*?<\/script>/g, "")
    .replace(/<link[^>]*as="script"[^>]*>/g, "");
  const htmlOpen = /<html[^>]*>/.exec(source)?.[0] ?? '<html lang="pt-BR">';
  const document = `<!DOCTYPE html>${htmlOpen}<head>${head}<title>Fixture</title></head><body class="min-h-svh"><div id="root">${serverHtml}</div><script type="module" src="/e2e/fixtures/${fixture}.fixture.tsx"></script></body></html>`;

  await page.route(
    (url) =>
      url.pathname !== HARNESS_PATH &&
      !url.pathname.startsWith("/_next") &&
      url.pathname !== "/icon.svg",
    async (route) => {
      const url = new URL(route.request().url());
      const response = await route.fetch({ url: `${origin}${url.pathname}${url.search}` });
      await route.fulfill({ response });
    },
  );
  await page.route(
    (url) => url.pathname === HARNESS_PATH,
    (route) => route.fulfill({ contentType: "text/html; charset=utf-8", body: document }),
  );
  await page.goto(`${HARNESS_PATH}${search}`);
}
