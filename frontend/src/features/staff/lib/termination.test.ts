import { describe, expect, it } from "vitest";

import { anEmployee } from "../test/factories";
import { accessLine, keepsAccess, terminatedToast, undoText } from "./termination";

const TODAY = "2026-11-26";
const ENDS_NOW = "O acesso de José à companhia termina assim que você desligar.";
const KEPT =
  "O acesso de José à companhia continua, porque ele foi adicionado como membro depois dessa data. Para tirar o acesso, remova-o em Membros.";
const UNDO = "Ele volta a aparecer como Ativo.";
const UNDO_WITHOUT_ACCESS = `${UNDO} Desfazer o desligamento não devolve o acesso. Para José voltar a usar o sistema, adicione-o de novo como membro.`;

const endsOn = (date: string) => `O acesso de José à companhia termina em ${date}, no dia seguinte ao último dia de trabalho.`;
const linked = { user_id: "u1", user_is_member: true, user_is_owner: false, user_member_since: "2024-03-01" };
const ended = { status: "terminated", terminated_on: "2026-11-20" } as const;

describe("accessLine", () => {
  it.each([
    ["today", "2026-11-26", endsOn("27/11/2026")],
    ["the end of a month", "2026-11-30", endsOn("01/12/2026")],
    ["the end of a year", "2026-12-31", endsOn("01/01/2027")],
    ["yesterday", "2026-11-25", ENDS_NOW],
    ["an empty field", "", ""],
    ["an incomplete date", "30/11", ""],
    ["a date that does not exist", "2026-02-30", ""],
  ])("speaks of %s", (_, lastDay, text) => {
    expect(accessLine(anEmployee(linked), lastDay, TODAY)).toBe(text);
  });

  it("says the access stays only when the member was added after the last day", () => {
    const back = anEmployee({ ...linked, user_member_since: "2026-11-05" });
    expect(accessLine(back, "2026-11-04", TODAY)).toBe(KEPT);
    expect(accessLine(back, "2026-11-05", TODAY)).toBe(ENDS_NOW);
  });

  it("says nothing without an account, for a former member, and for an owner", () => {
    expect(accessLine(anEmployee(), TODAY, TODAY)).toBe("");
    expect(
      accessLine(anEmployee({ user_id: "u1", user_is_member: false, user_is_owner: false }), TODAY, TODAY),
    ).toBe("");
    expect(accessLine(anEmployee({ ...linked, user_is_owner: true }), TODAY, TODAY)).toBe("");
  });
});

describe("keepsAccess", () => {
  it("holds for an owner and for a member added after the last day", () => {
    expect(keepsAccess(anEmployee({ ...linked, ...ended, user_is_owner: true }))).toBe(true);
    expect(keepsAccess(anEmployee({ ...linked, ...ended, user_member_since: "2026-11-21" }))).toBe(true);
  });

  it("does not read a member whose access is about to end as one who kept it", () => {
    expect(keepsAccess(anEmployee({ ...linked, ...ended }))).toBe(false);
    expect(keepsAccess(anEmployee({ ...linked, ...ended, user_member_since: "2026-11-20" }))).toBe(false);
  });

  it("does not hold before the effect day", () => {
    expect(keepsAccess(anEmployee({ ...linked, terminated_on: "2026-11-30", user_is_owner: true }))).toBe(false);
  });
});

describe("undoText", () => {
  it.each([
    ["the access was removed", { ...ended, user_id: "u1", user_is_member: false, user_is_owner: false }, UNDO_WITHOUT_ACCESS],
    ["the access is about to end", { ...linked, ...ended }, UNDO_WITHOUT_ACCESS],
    ["there is no account", { ...ended }, UNDO],
    ["the account is an owner's", { ...linked, ...ended, user_is_owner: true }, UNDO],
    ["the member was added back", { ...linked, ...ended, user_member_since: "2026-11-21" }, UNDO],
    ["the effect day has not come", { ...linked, terminated_on: "2026-11-30" }, UNDO],
  ])("when %s", (_, overrides, text) => {
    expect(undoText(anEmployee(overrides))).toBe(text);
  });
});

describe("terminatedToast", () => {
  it("never says the access was removed, and names an owner who keeps it", () => {
    expect(terminatedToast(anEmployee(linked))).toBe("Funcionário desligado.");
    expect(terminatedToast(anEmployee({ ...linked, user_is_owner: true }))).toBe(
      "Funcionário desligado. José continua com o acesso, porque está entre os donos da companhia.",
    );
  });
});
