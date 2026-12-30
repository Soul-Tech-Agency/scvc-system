import { describe, expect, it } from "vitest";

import { MACHINE_MESSAGES, machineSchema } from "./machine-schema";

describe("machineSchema", () => {
  it("trims the texts and sends no plate when it is blank", () => {
    expect(machineSchema.parse({ name: " Trator azul ", kind: "tractor", identification: "  " })).toEqual({
      name: "Trator azul",
      kind: "tractor",
      identification: null,
    });
  });

  it("asks for the name and the type, and limits the plate", () => {
    const result = machineSchema.safeParse({ name: "", kind: "", identification: "a".repeat(201) });

    expect(result.error?.issues.map((issue) => [issue.path[0], issue.message])).toEqual([
      ["name", MACHINE_MESSAGES.name],
      ["kind", MACHINE_MESSAGES.kind],
      ["identification", MACHINE_MESSAGES.identification],
    ]);
  });
});
