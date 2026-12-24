import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

import { describe, expect, it } from "vitest";

import {
  REMEMBERED_SCREENS,
  carriesChoices,
  cleanValues,
  permittedValues,
  rememberedParamsOf,
  rememberedValuesIn,
  type RememberedParams,
} from "@/lib/remembered-screens";

const SRC = join(import.meta.dirname, "..");
const APP = join(SRC, "app", "(app)");
const ID = "01960000-0000-7000-8000-000000000001";

const NOT_REMEMBERED: Readonly<Record<string, string>> = {
  "/lavoura/propriedades": "has only the search",
  "/financeiro/resumo-por-categoria": "leaves in item 2 of the round",
  "/secagem/custo": "leaves in item 2 of the round",
  "/secagem/secadores": "leaves in item 2 of the round",
  "/secagem/silos": "leaves in item 2 of the round",
  "/secagem/turnos": "leaves in item 2 of the round",
};

function filesUnder(directory: string): string[] {
  return readdirSync(directory).flatMap((name) => {
    const path = join(directory, name);
    return statSync(path).isDirectory() ? filesUnder(path) : [path];
  });
}

function listRoutes(): string[] {
  return filesUnder(APP)
    .filter((path) => path.endsWith("page.tsx") && !path.includes("["))
    .filter((path) => {
      const imports = [...readFileSync(path, "utf8").matchAll(/from "@\/(features\/[^"]+)"/g)].map((match) => match[1]);
      return imports.some((name) => {
        const file = join(SRC, `${name}.tsx`);
        return existsSync(file) && /\buse(ListFilters|PeriodParams)\(/.test(readFileSync(file, "utf8"));
      });
    })
    .map((path) => path.slice(APP.length, -"/page.tsx".length));
}

function paramsOf(screen: string): RememberedParams {
  const params = rememberedParamsOf(screen);
  if (!params) throw new Error(`${screen} is not remembered`);
  return params;
}

describe("the remembered screens", () => {
  it("are pages that exist", () => {
    const missing = Object.keys(REMEMBERED_SCREENS).filter((screen) => !existsSync(join(APP, screen, "page.tsx")));

    expect(missing).toEqual([]);
  });

  it("include every list with filters, or say why not", () => {
    const forgotten = listRoutes().filter(
      (route) => !Object.hasOwn(REMEMBERED_SCREENS, route) && !Object.hasOwn(NOT_REMEMBERED, route),
    );

    expect(listRoutes().length).toBeGreaterThan(30);
    expect(forgotten).toEqual([]);
  });

  it("never keep the search, the page, a number, a document, a route or a person's name", () => {
    const kept = Object.values(REMEMBERED_SCREENS).flatMap((params) => Object.keys(params));

    for (const name of ["busca", "pagina", "numero", "documento", "rota", "solicitante"]) {
      expect(kept).not.toContain(name);
    }
  });

  it("does not know a page that is not a list", () => {
    expect(rememberedParamsOf("/estoque/produtos/novo")).toBeNull();
    expect(rememberedParamsOf("constructor")).toBeNull();
  });
});

describe("the values that can be saved", () => {
  const params = paramsOf("/estoque/saldos");

  it("are ids, options and dates", () => {
    expect(cleanValues(params, { produto: ID, safra: "todas", categoria: "grain", por_pagina: "50" })).toEqual({
      produto: ID,
      safra: "todas",
      categoria: "grain",
      por_pagina: "50",
    });
  });

  it("are never free text, unknown names or other types", () => {
    expect(cleanValues(params, { produto: "Maria Souza", dono: "12345678901", busca: "soja", tipo: 3 })).toEqual({});
    expect(cleanValues(params, null)).toEqual({});
    expect(cleanValues(params, "texto")).toEqual({});
  });

  it("keep the prefix of an employee and the word for who left", () => {
    const tasks = paramsOf("/tarefas");

    expect(cleanValues(tasks, { responsavel: `f.${ID}` })).toEqual({ responsavel: `f.${ID}` });
    expect(cleanValues(tasks, { responsavel: "ex" })).toEqual({ responsavel: "ex" });
  });

  it("leave out the search, the page and the link to one record", () => {
    const search = new URLSearchParams(`busca=soja&pagina=3&origem=ticket&origem_id=${ID}&situacao=open`);

    expect(rememberedValuesIn(paramsOf("/financeiro/contas-a-pagar"), search)).toEqual({ situacao: "open" });
  });
});

describe("a link", () => {
  it("carries choices when it has any param of its own", () => {
    expect(carriesChoices(new URLSearchParams("produto=x"))).toBe(true);
    expect(carriesChoices(new URLSearchParams("busca=soja"))).toBe(true);
    expect(carriesChoices(new URLSearchParams("pagina=2"))).toBe(true);
  });

  it("carries none when it is bare or only picks the tab", () => {
    expect(carriesChoices(new URLSearchParams())).toBe(false);
    expect(carriesChoices(new URLSearchParams("aba=historico"))).toBe(false);
  });
});

describe("a permission that was lost", () => {
  it("drops the filters it allowed and what depends on them", () => {
    const screen = "/balanca/tickets";
    const values = { parceiro: ID, papel: "producer", produto: ID, situacao: "posted" };

    expect(permittedValues(screen, paramsOf(screen), values, (permission) => permission !== "partner:read")).toEqual({
      produto: ID,
      situacao: "posted",
    });
  });

  it("keeps an option that shares its name with a record", () => {
    const screen = "/estoque/saldos";

    expect(permittedValues(screen, paramsOf(screen), { categoria: "grain" }, () => false)).toEqual({ categoria: "grain" });
  });
});
