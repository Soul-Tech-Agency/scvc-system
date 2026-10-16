import { describe, expect, it } from "vitest";

import { NAME_MESSAGES } from "@/lib/form-schemas";

import { INTEGRATION_KEY_MESSAGES, integrationKeySchema } from "./integration-key-schema";

function messages(input: unknown): string[] {
  const result = integrationKeySchema.safeParse(input);
  return result.success ? [] : result.error.issues.map((issue) => issue.message);
}

describe("integrationKeySchema", () => {
  it("accepts a name and at least one permission, trimming the name", () => {
    expect(
      integrationKeySchema.parse({ name: "  Automação da balança ", permissions: ["ticket:create"] }),
    ).toEqual({ name: "Automação da balança", permissions: ["ticket:create"] });
  });

  it("asks for a name", () => {
    expect(messages({ name: "   ", permissions: ["ticket:read"] })).toEqual([
      INTEGRATION_KEY_MESSAGES.name,
    ]);
    expect(INTEGRATION_KEY_MESSAGES.name).toBe("Informe um nome para a chave.");
  });

  it("asks for at least one permission", () => {
    expect(messages({ name: "Leitor", permissions: [] })).toEqual([
      "Marque pelo menos uma permissão.",
    ]);
  });

  it("guards the name like the API: 200 characters and no control characters", () => {
    expect(messages({ name: "a".repeat(200), permissions: ["ticket:read"] })).toEqual([]);
    expect(messages({ name: "a".repeat(201), permissions: ["ticket:read"] })).toEqual([
      NAME_MESSAGES.tooLong,
    ]);
    expect(messages({ name: "Balança\u0007", permissions: ["ticket:read"] })).toEqual([
      NAME_MESSAGES.invalid,
    ]);
  });
});
