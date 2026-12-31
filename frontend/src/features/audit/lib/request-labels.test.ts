import { describe, expect, it } from "vitest";

import {
  METHOD_OPTIONS,
  STATUS_OPTIONS,
  methodType,
  methodWord,
  paramPairs,
  requestTitle,
  statusLook,
  statusText,
} from "./request-labels";

describe("request labels", () => {
  it("names the methods and keeps other verbs as they came", () => {
    expect(methodWord("GET")).toBe("Consulta");
    expect(methodWord("post")).toBe("Envio");
    expect(methodWord("PUT")).toBe("Substituição");
    expect(methodWord("HEAD")).toBe("HEAD");
    expect(methodType("PATCH")).toBe("Alteração (PATCH)");
    expect(methodType("put")).toBe("Substituição (PUT)");
    expect(methodType("DELETE")).toBe("Remoção (DELETE)");
    expect(requestTitle("GET", "/partners")).toBe("Consulta de /partners");
    expect(METHOD_OPTIONS.map((option) => option.label)).toEqual([
      "Consulta (GET)",
      "Envio (POST)",
      "Alteração (PATCH)",
      "Substituição (PUT)",
      "Remoção (DELETE)",
    ]);
  });

  it("gives each result a word, a number, and an icon", () => {
    expect(statusLook(200)).toMatchObject({ variant: "success", label: "Concluída 200" });
    expect(statusLook(403)).toMatchObject({ variant: "warning", label: "Recusada 403" });
    expect(statusLook(500)).toMatchObject({ variant: "destructive", label: "Com erro 500" });
    expect(statusLook(302)).toMatchObject({ variant: "outline", label: "Código 302" });
    expect(statusText(200)).toBe("Concluída (200)");
    expect(statusText(204)).toBe("Concluída sem retorno (204)");
    expect(statusText(503)).toBe("Sistema ocupado (503)");
    expect(statusText(403)).toBe("Sem permissão (403)");
    expect(statusText(418)).toBe("Recusada (418)");
    expect(statusText(302)).toBe("Código 302");
    expect(STATUS_OPTIONS.map((option) => option.label)).toEqual([
      "Concluída (200)",
      "Criada (201)",
      "Aceita (202)",
      "Concluída sem retorno (204)",
      "Pedido inválido (400)",
      "Sem login (401)",
      "Sem permissão (403)",
      "Não encontrada (404)",
      "Conflito (409)",
      "Dados recusados (422)",
      "Muitas tentativas (429)",
      "Erro interno (500)",
      "Serviço externo (502)",
      "Sistema ocupado (503)",
    ]);
  });

  it("writes the parameters in words, with the anonymized ones as not kept", () => {
    expect(paramPairs({ page: 2, per_page: 20, search: "[anonymized]", scale_id: "s1" })).toEqual([
      { key: "page", label: "Página", value: "2", known: true },
      { key: "per_page", label: "Linhas por página", value: "20", known: true },
      { key: "search", label: "Busca", value: "não guardado", known: true },
      { key: "scale_id", label: "scale_id", value: "s1", known: false },
    ]);
    expect(paramPairs({})).toEqual([]);
    expect(paramPairs(null)).toEqual([]);
  });
});
