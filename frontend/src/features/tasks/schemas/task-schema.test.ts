import { describe, expect, it } from "vitest";

import { MAX_RESPONSIBLES, emptyTask, taskSchema } from "./task-schema";

describe("taskSchema", () => {
  const valid = { ...emptyTask("me", "area"), title: "Trocar lâmpada" };

  it("accepts up to 10 responsáveis and refuses more", () => {
    const ids = Array.from({ length: MAX_RESPONSIBLES + 1 }, (_, index) => ({ kind: "member" as const, id: `u${index}` }));
    expect(taskSchema().safeParse({ ...valid, responsibles: ids.slice(0, MAX_RESPONSIBLES) }).success).toBe(true);
    const result = taskSchema().safeParse({ ...valid, responsibles: ids });
    expect(result.success).toBe(false);
    expect(result.error?.issues.map((issue) => issue.message)).toContain("Escolha no máximo 10 responsáveis.");
  });
});
