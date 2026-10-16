import type { Page, Request } from "@playwright/test";

import {
  aBuildingExport,
  aReadyExport,
  anExpiredExport,
  exportsPage,
} from "@/features/data_export/test/factories";

import { waitForHydration } from "./support/hydration";
import { sessionEndsOnUnauthorized } from "./support/session-ends";
import {
  API_URL,
  mockApi,
  owner,
  signedIn,
  storeActiveCompany,
  type Handlers,
  type Reply,
} from "./support/mock-api";

export { API_URL };

export const EXPORTS_PATH = "/companhias/exportacoes";
export const NOW = new Date("2026-10-16T15:00:00Z");
export const DOWNLOAD_NAME = "Baixar .zip de Cerealista Antiga, 48,3 MB";
export const STILL_BUILDING =
  "Ainda estamos montando o arquivo. Avisamos por e-mail e WhatsApp quando estiver pronto.";

export const ready = aReadyExport();
export const building = aBuildingExport();
export const expired = anExpiredExport();
export const everyState = exportsPage([ready, building, expired]);

export const reply = (body: unknown, status = 200): Reply => ({ status, body });

export type ListReplies =
  | Reply
  | Reply[]
  | ((call: number, request: Request) => Reply | Promise<Reply>);

export type OpenOptions = {
  list?: ListReplies;
  presence?: Reply;
  company?: boolean;
  clock?: "fixed" | "installed" | "none";
  path?: string;
  handlers?: Handlers;
  sessionEnds?: boolean;
  beforeGoto?: (page: Page) => Promise<void>;
};

export function isListRead(request: Request): boolean {
  return new URL(request.url()).searchParams.has("page");
}

function listHandler(replies: ListReplies, presence: Reply, counter: { value: number }) {
  return (request: Request): Reply | Promise<Reply> => {
    if (!isListRead(request)) return presence;
    counter.value += 1;
    if (typeof replies === "function") return replies(counter.value, request);
    if (Array.isArray(replies)) return replies[Math.min(counter.value, replies.length) - 1];
    return replies;
  };
}

export async function openExports(
  page: Page,
  {
    list = reply(everyState),
    presence = reply(exportsPage([])),
    company = true,
    clock = "fixed",
    path = EXPORTS_PATH,
    handlers = {},
    sessionEnds = false,
    beforeGoto,
  }: OpenOptions = {},
) {
  const counter = { value: 0 };
  if (clock === "installed") await page.clock.install({ time: NOW });
  else if (clock === "fixed") await page.clock.setFixedTime(NOW);
  if (company) await storeActiveCompany(page, owner.id);
  const all: Handlers = {
    ...signedIn(),
    "GET /company-exports": listHandler(list, presence, counter),
    ...handlers,
  };
  const calls = await mockApi(page, sessionEnds ? sessionEndsOnUnauthorized(all) : all);
  if (beforeGoto) await beforeGoto(page);
  await page.goto(path);
  await waitForHydration(page);
  return { calls, listReads: () => counter.value };
}

export const unauthenticated = (): Reply => ({
  status: 401,
  body: { error: { code: "unauthenticated", message: "Sua sessão terminou. Entre de novo para continuar.", field: null } },
});

export { exportsPage };
