import { describe, expect, it } from "vitest";

import {
  isPublicPath,
  withReturnPath,
  safeReturnPath,
  sessionLostHref,
  signInHref,
} from "./return-path";

describe("safeReturnPath", () => {
  it.each(["/parceiros", "/parceiros?busca=joao&pagina=2", "/membros/42"])(
    "keeps the relative path %s",
    (path) => {
      expect(safeReturnPath(path)).toBe(path);
    },
  );

  it.each([
    null,
    undefined,
    "",
    "parceiros",
    "//evil.example",
    "/\\evil.example",
    "https://evil.example",
    "javascript:alert(1)",
    "/\t/evil.example",
  ])("rejects %s", (value) => {
    expect(safeReturnPath(value)).toBeNull();
  });
});

describe("signInHref", () => {
  it("keeps the return path and the reason", () => {
    expect(signInHref("/parceiros?busca=joao", "sessao")).toBe(
      "/entrar?retorno=%2Fparceiros%3Fbusca%3Djoao&motivo=sessao",
    );
  });

  it("drops an unsafe or root return path", () => {
    expect(signInHref("//evil.example")).toBe("/entrar");
    expect(signInHref("/", "sessao")).toBe("/entrar?motivo=sessao");
  });
});

describe("isPublicPath", () => {
  it.each(["/entrar", "/cadastro", "/confirmar", "/entrar/algo"])(
    "is true for %s",
    (path) => {
      expect(isPublicPath(path)).toBe(true);
    },
  );

  it.each(["/", "/parceiros", "/entrarx"])("is false for %s", (path) => {
    expect(isPublicPath(path)).toBe(false);
  });
});

describe("sessionLostHref", () => {
  it("sends to /entrar with the current path and motivo=sessao", () => {
    expect(
      sessionLostHref({ pathname: "/membros", search: "?pagina=2" }),
    ).toBe("/entrar?retorno=%2Fmembros%3Fpagina%3D2&motivo=sessao");
  });

  it("does nothing on the public pages", () => {
    expect(sessionLostHref({ pathname: "/entrar", search: "" })).toBeNull();
    expect(sessionLostHref({ pathname: "/confirmar", search: "" })).toBeNull();
  });
});

describe("withReturnPath", () => {
  it("keeps a relative return path in retorno", () => {
    expect(withReturnPath("/cadastro", "/parceiros?busca=joao")).toBe(
      "/cadastro?retorno=%2Fparceiros%3Fbusca%3Djoao",
    );
  });

  it("drops an unsafe, empty, or home return path", () => {
    expect(withReturnPath("/cadastro", "//evil.example")).toBe("/cadastro");
    expect(withReturnPath("/cadastro", null)).toBe("/cadastro");
    expect(withReturnPath("/cadastro", "/")).toBe("/cadastro");
  });
});
