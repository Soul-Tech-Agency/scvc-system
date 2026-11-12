import { describe, expect, it } from "vitest";

import { signInHref } from "@/lib/return-path";

import { parseAttachLink } from "./link";

const COMPANY = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10";
const A = "5e1d9a40-2c7b-4f61-8d0e-3b9a7c2e1f55";
const B = "6a7b8c9d-0e1f-4a2b-9c3d-4e5f6a7b8c9d";

function parse(query: string) {
  return parseAttachLink(new URLSearchParams(query));
}

describe("parseAttachLink", () => {
  it("reads the ADR 0023 example", () => {
    expect(parse(`empresa=${COMPANY}&alvo=baixa&ids=${A}&tipo=comprovante`)).toEqual({ companyId: COMPANY, kind: "baixa", ids: [A], type: "comprovante" });
  });

  it("drops duplicate ids keeping the order and ignores unknown parameters", () => {
    expect(parse(`empresa=${COMPANY}&alvo=conta&ids=${B},${A},${B}&x=1`)?.ids).toEqual([B, A]);
  });

  it("ignores an unknown tipo and never keeps one on a contract", () => {
    expect(parse(`empresa=${COMPANY}&alvo=conta&ids=${A}&tipo=zzz`)?.type).toBeNull();
    expect(parse(`empresa=${COMPANY}&alvo=contrato&ids=${A}&tipo=outro`)?.type).toBeNull();
  });

  it.each([
    ["no company", `alvo=conta&ids=${A}`],
    ["a malformed company", `empresa=abc&alvo=conta&ids=${A}`],
    ["an unknown alvo", `empresa=${COMPANY}&alvo=nota&ids=${A}`],
    ["no ids", `empresa=${COMPANY}&alvo=conta`],
    ["a malformed id", `empresa=${COMPANY}&alvo=conta&ids=${A},xyz`],
    ["an uppercase id", `empresa=${COMPANY}&alvo=conta&ids=${A.toUpperCase()}`],
    ["two contracts", `empresa=${COMPANY}&alvo=contrato&ids=${A},${B}`],
  ])("is incomplete with %s", (_name, query) => {
    expect(parse(query)).toBeNull();
  });

  it("is incomplete with more than 50 ids", () => {
    const ids = Array.from({ length: 51 }, (_, index) => `00000000-0000-4000-8000-${String(index).padStart(12, "0")}`).join(",");
    expect(parse(`empresa=${COMPANY}&alvo=conta&ids=${ids}`)).toBeNull();
  });

  it("keeps the whole link when the login sends the member back (AC-5)", () => {
    const path = `/anexar?empresa=${COMPANY}&alvo=baixa&ids=${A}`;
    expect(new URLSearchParams(signInHref(path).split("?")[1]).get("retorno")).toBe(path);
  });
});
