import { describe, expect, it } from "vitest";

import { needYouText, taskNoticeLines } from "./task-notice";

describe("task notice texts", () => {
  it("draws one line per deadline above zero, in the singular and in the plural, and leaves the new ones to the bell", () => {
    const texts = (notice: Parameters<typeof taskNoticeLines>[0]) => taskNoticeLines(notice).map(({ text }) => text);

    expect(texts({ new: 1, due_today: 1, overdue: 1, total: 2 })).toEqual([
      "1 tarefa sua vence hoje",
      "1 tarefa sua está atrasada",
    ]);
    expect(texts({ new: 2, due_today: 0, overdue: 3, total: 4 })).toEqual(["3 tarefas suas estão atrasadas"]);
    expect(texts({ new: 0, due_today: 2, overdue: 0, total: 2 })).toEqual(["2 tarefas suas vencem hoje"]);
    expect(texts({ new: 2, due_today: 0, overdue: 0, total: 2 })).toEqual([]);
    expect(texts(undefined)).toEqual([]);
  });

  it("says how many need the person", () => {
    expect(needYouText(1)).toBe("1 precisa de você");
    expect(needYouText(4)).toBe("4 precisam de você");
  });
});
