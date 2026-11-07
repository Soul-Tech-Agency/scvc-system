import { describe, expect, it } from "vitest";

import { aResponsible } from "../test/factories";
import { personLabel, personSpoken, responsiblesText } from "./person-label";

const employee = { kind: "employee" as const, member: false, user_id: null };

describe("personLabel", () => {
  it("writes the marks of the design table, row by row", () => {
    expect(personLabel(aResponsible({ name: "João Silva" }))).toBe("João Silva");
    expect(personLabel(aResponsible({ name: "Maria Souza", status: "removed", member: false }))).toBe("Maria Souza (não é mais membro)");
    expect(personLabel(aResponsible({ name: null, status: "removed", member: false }))).toBe("—");
    expect(personLabel(aResponsible({ ...employee, name: "Luiz Rocha", access: true }))).toBe("Luiz Rocha");
    expect(personLabel(aResponsible({ ...employee, name: "Pedro Lima", access: false }))).toBe("Pedro Lima (sem acesso)");
    expect(personLabel(aResponsible({ ...employee, name: "Pedro Lima", access: false, status: "terminated" }))).toBe("Pedro Lima (desligado)");
    expect(personLabel(aResponsible({ ...employee, name: null, status: "removed" }))).toBe("Funcionário removido");
    expect(personLabel(aResponsible({ ...employee, name: null, hidden: true }))).toBe("Funcionário (oculto)");
  });

  it("speaks a purged member as a removed person", () => {
    expect(personSpoken(aResponsible({ name: null, status: "removed", member: false }))).toBe("pessoa removida");
  });

  it("keeps each mark with its name in a list", () => {
    expect(
      responsiblesText([aResponsible(), aResponsible({ ...employee, name: "Pedro Lima", access: false })]),
    ).toBe("João Silva, Pedro Lima (sem acesso)");
  });
});
