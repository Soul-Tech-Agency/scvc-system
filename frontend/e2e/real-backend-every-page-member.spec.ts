import { expect, test, type Page } from "@playwright/test";

import {
  ACCEPTED,
  EXCLUDED,
  ONLY,
  ORIGIN,
  PAGES,
  REFUSED,
  company,
  recordPage,
  records,
  watch,
  type Ids,
  type Kind,
} from "./support/every-page";
import { waitForHydration } from "./support/hydration";
import { API_URL } from "./support/mock-api";
import { BACKEND_LOG } from "./support/real-backend";
import { api, newMember, picture, type World } from "./support/real-backend-world";

test.skip(!BACKEND_LOG, "Runs only against a real backend: set E2E_BACKEND_LOG to its log file.");
test.describe.configure({ retries: 0 });

const FORBIDDEN = "Sem permissão para ver esta página";
const CHANGES = new RegExp(
  "^(Novo|Nova|Cadastrar|Adicionar|Registrar|Criar|Lançar|Salvar|Editar|Importar|Emitir|Convidar|Anexar|Enviar|" +
    "Marcar|Corrigir|Confirmar|Fechar|Pagar|Receber|Cancelar|Remover|Apagar|Responder|Definir|Aprovar|Vincular|" +
    "Ligar|Usar|Desfazer|Estornar|Gerar|Publicar|Dividir|Conectar|Trocar|Mudar|Reabrir|Encerrar|Inutilizar)(?![\\p{L}])",
  "u",
);

// What any person may do with their own account, whatever the company lets them do.
const OWN_ACCOUNT = ["/perfil", "/perfil/sessoes", "/companhias", "/companhias/nova", "/inicio", "/meu-ponto"];

// Records that belong to the owner as a person, not to the company.
const NOT_THE_MEMBERS: Record<string, string> = {
  "/painel/[card_id]": "each person has their own dashboard",
  "/companhias/removidas/[id]/apagar": "only who owned the removed company sees it",
};

type Role = {
  name: string;
  kinds: Kind[];
  permissions: (catalog: string[]) => string[];
  may: (path: string, button: string) => boolean;
};

const ROLES: Role[] = [
  {
    name: "somebody who only reads",
    kinds: ["grain_merchant", "farm"],
    permissions: (catalog) => catalog.filter((code) => /:(read|watch)$/.test(code)),
    may: () => false,
  },
  {
    name: "the person at the scale",
    kinds: ["grain_merchant"],
    permissions: () => ["ticket:read", "ticket:create", "manual_ticket:create", "partner:read", "product:read"],
    may: (path, button) => path === "/balanca/tickets/novo" || /ticket/i.test(button),
  },
];

async function visit(page: Page, seen: string[], route: string, path: string, role: Role): Promise<string[]> {
  const found: string[] = [];
  seen.length = 0;
  let opened = true;
  try {
    await page.goto(path, { timeout: 20_000 });
    await waitForHydration(page);
    const heading = page.getByRole("heading", { level: 1 }).first();
    await heading.waitFor({ timeout: 15_000 });
    // A page that keeps asking the server never goes idle.
    await page.waitForLoadState("networkidle", { timeout: 5_000 }).catch(() => undefined);
    await expect(page.locator('main [aria-busy="true"]').filter({ visible: true }), "still loading").toHaveCount(0);
    const title = (await heading.innerText()).trim();
    opened = title !== FORBIDDEN && title !== REFUSED;
    if (/não encontrad|Não foi possível/i.test(title) && !(route in NOT_THE_MEMBERS)) {
      found.push(`heading "${title}"`);
    }
    const failed = page.getByText(/Não foi possível carregar/).filter({ visible: true });
    const retry = page.getByRole("button", { name: "Tentar de novo" });
    if ((await failed.count()) + (await retry.count()) > 0) {
      found.push(`error block: ${(await page.getByRole("main").innerText()).replace(/\s+/g, " ").slice(0, 200)}`);
    }
    const mainActions = page
      .locator('main [data-slot="page-header-primary"] :is(a, button), main [data-slot="button"][data-variant="default"]')
      .filter({ visible: true });
    for (const action of await mainActions.all()) {
      if (!(await action.isEnabled())) continue;
      const label = (await action.innerText()).trim();
      if (CHANGES.test(label) && !OWN_ACCOUNT.includes(route) && !role.may(route, label)) {
        const problem = `offers "${label}" as a main action`;
        if (!found.includes(problem)) found.push(problem);
      }
    }
    if (found.length > 0) {
      await picture(page, `membro-${route.slice(1).replace(/\//g, "-").replace(/[[\]]/g, "")}`);
    }
  } catch (error) {
    found.push(String(error).split("\n").slice(0, 3).join(" "));
  }
  // A page that says no may have asked the server and been told no.
  const answers = seen.filter((line) => opened || !/^\S+ 403 /.test(line));
  return [...found, ...answers]
    .map((problem) => `${path}: ${problem}`)
    .filter((problem) => !ACCEPTED[route]?.some((accepted) => accepted.test(problem)))
    .filter((problem) => !(route in NOT_THE_MEMBERS && / 404 /.test(problem)));
}

async function permissionsOf(world: World): Promise<string[]> {
  const response = await world.request.get(`${API_URL}/permissions`, {
    headers: { Origin: ORIGIN, "X-Company-Id": world.companyId },
  });
  expect(response.status(), await response.text()).toBe(200);
  return ((await response.json()) as { data: string[] }).data;
}

for (const role of ROLES) {
  for (const kind of role.kinds) {
    const other: Kind = kind === "farm" ? "grain_merchant" : "farm";
    const shown = PAGES.filter((route) => !(route in EXCLUDED));

    for (const withRecords of [false, true]) {
      for (const half of [0, 1]) {
        const what = withRecords ? "record" : "fixed";
        test(`${what} pages for ${role.name}, ${kind}, half ${half + 1}`, async ({ page, browser }) => {
          test.setTimeout(600_000);
          const world = await company(page, kind);
          const problems: string[] = [];
          const ids: Ids = withRecords ? await records(world, browser, kind, problems) : {};
          const member = await newMember(browser, world, role.permissions(await permissionsOf(world)));
          const seen = watch(member.page);
          const routes = shown.filter((route) => route.includes("[") === withRecords);
          for (const route of routes.filter((_, index) => index % 2 === half)) {
            const path = withRecords ? recordPage(route, ids, ONLY[other].test(route)).path : route;
            if (path) problems.push(...(await visit(member.page, seen, route, path, role)));
          }
          await member.page.context().close();
          expect(problems).toEqual([]);
        });
      }
    }
  }
}
