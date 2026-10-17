import { describe, expect, it, vi } from "vitest";

import {
  DRAFT_PREFIX,
  DRAFT_TTL_MS,
  clearAllDrafts,
  clearCompanyDrafts,
  draftKey,
  draftSnapshot,
  mergeDraftValues,
  purgeExpiredDrafts,
  readDraft,
  removeDraft,
  writeDraft,
  type StepDraft,
} from "./drafts";

const NOW = Date.parse("2026-10-17T15:00:00Z");

function draft(overrides: Partial<StepDraft> = {}): StepDraft {
  return {
    version: 1,
    savedAt: new Date(NOW).toISOString(),
    step: "a",
    furthest: "a",
    values: { name: "Pedro" },
    omitted: [],
    ...overrides,
  };
}

function keysInTab(): string[] {
  const keys: string[] = [];
  for (let index = 0; index < window.sessionStorage.length; index += 1) {
    keys.push(window.sessionStorage.key(index) ?? "");
  }
  return keys.sort();
}

describe("the key of a draft", () => {
  it("is rascunho:{user}:{company}:{form}", () => {
    expect(DRAFT_PREFIX).toBe("rascunho:");
    expect(draftKey("u1", "c1", "parceiro")).toBe("rascunho:u1:c1:parceiro");
  });

  it("keeps the record's id inside the form's part, so a draft never crosses to another record", () => {
    expect(draftKey("u1", "c1", "conta-para-pagamento:p1")).toBe("rascunho:u1:c1:conta-para-pagamento:p1");
    expect(draftKey("u1", "c1", "conta-para-pagamento:p1")).not.toBe(
      draftKey("u1", "c1", "conta-para-pagamento:p2"),
    );
  });

  it("differs by user, by company, and by form", () => {
    const keys = new Set([
      draftKey("u1", "c1", "f"),
      draftKey("u2", "c1", "f"),
      draftKey("u1", "c2", "f"),
      draftKey("u1", "c1", "g"),
    ]);
    expect(keys.size).toBe(4);
  });
});

describe("the expiry of a draft", () => {
  it("still holds at exactly 8 hours and is gone a millisecond later", () => {
    const key = draftKey("u1", "c1", "f");
    writeDraft(key, draft());

    expect(readDraft(key, 1, NOW + DRAFT_TTL_MS)).not.toBeNull();
    expect(readDraft(key, 1, NOW + DRAFT_TTL_MS + 1)).toBeNull();
    expect(window.sessionStorage.getItem(key)).toBeNull();
  });

  it("counts from the last change, which is the time the draft carries", () => {
    const key = draftKey("u1", "c1", "f");
    writeDraft(key, draft({ savedAt: new Date(NOW - 7 * 60 * 60 * 1000).toISOString() }));

    expect(readDraft(key, 1, NOW)).not.toBeNull();
    expect(readDraft(key, 1, NOW + 61 * 60 * 1000)).toBeNull();
  });

  it("refuses a time in the future beyond 8 hours and a time it can not read", () => {
    const key = draftKey("u1", "c1", "f");
    writeDraft(key, draft({ savedAt: new Date(NOW + DRAFT_TTL_MS + 60_000).toISOString() }));
    expect(readDraft(key, 1, NOW)).toBeNull();

    writeDraft(key, draft({ savedAt: "ontem" }));
    expect(readDraft(key, 1, NOW)).toBeNull();
  });

  it("is deleted for every expired draft at the start, leaving the others and what is not a draft", () => {
    window.sessionStorage.setItem("outra-coisa", "valor");
    window.sessionStorage.setItem(draftKey("u1", "c1", "velho"), JSON.stringify(draft({ savedAt: new Date(NOW - DRAFT_TTL_MS - 1).toISOString() })));
    window.sessionStorage.setItem(draftKey("u1", "c1", "novo"), JSON.stringify(draft()));
    window.sessionStorage.setItem(draftKey("u1", "c1", "quebrado"), "{");
    window.sessionStorage.setItem(draftKey("u1", "c1", "sem-forma"), JSON.stringify({ version: 1 }));

    purgeExpiredDrafts(NOW);

    expect(keysInTab()).toEqual(["outra-coisa", draftKey("u1", "c1", "novo")].sort());
  });
});

describe("clearing drafts", () => {
  it("clears the drafts of one company by its whole id, not by a prefix of it", () => {
    for (const company of ["c1", "c10", "c1x"]) {
      window.sessionStorage.setItem(draftKey("u1", company, "f"), JSON.stringify(draft()));
    }

    clearCompanyDrafts("c1");

    expect(keysInTab()).toEqual([draftKey("u1", "c10", "f"), draftKey("u1", "c1x", "f")].sort());
  });

  it("clears a company's drafts whatever the user or the form, even a form that holds a colon", () => {
    window.sessionStorage.setItem(draftKey("u1", "c1", "conta-para-pagamento:p1"), JSON.stringify(draft()));
    window.sessionStorage.setItem(draftKey("u2", "c1", "parceiro"), JSON.stringify(draft()));
    window.sessionStorage.setItem(draftKey("u1", "c2", "conta-para-pagamento:c1"), JSON.stringify(draft()));

    clearCompanyDrafts("c1");

    expect(keysInTab()).toEqual([draftKey("u1", "c2", "conta-para-pagamento:c1")]);
  });

  it("clears every draft of the tab and nothing else the browser keeps", () => {
    window.sessionStorage.setItem("outra-coisa", "valor");
    window.localStorage.setItem("active_company_id", "c1");
    window.sessionStorage.setItem(draftKey("u1", "c1", "f"), JSON.stringify(draft()));
    window.sessionStorage.setItem(draftKey("u2", "c2", "g"), JSON.stringify(draft()));

    clearAllDrafts();

    expect(keysInTab()).toEqual(["outra-coisa"]);
    expect(window.localStorage.getItem("active_company_id")).toBe("c1");
  });

  it("removes one draft and no other", () => {
    const keep = draftKey("u1", "c1", "g");
    const drop = draftKey("u1", "c1", "f");
    writeDraft(keep, draft());
    writeDraft(drop, draft());

    removeDraft(drop);

    expect(keysInTab()).toEqual([keep]);
  });
});

describe("a browser that keeps nothing", () => {
  it("never throws when the storage is full", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new DOMException("cheio", "QuotaExceededError");
    });

    expect(() => writeDraft(draftKey("u1", "c1", "f"), draft())).not.toThrow();
  });

  it("never throws when the storage is blocked, and finds no draft", () => {
    const blocked = vi.spyOn(window, "sessionStorage", "get").mockImplementation(() => {
      throw new DOMException("bloqueado", "SecurityError");
    });
    const key = draftKey("u1", "c1", "f");

    try {
      expect(() => writeDraft(key, draft())).not.toThrow();
      expect(readDraft(key, 1)).toBeNull();
      expect(() => removeDraft(key)).not.toThrow();
      expect(() => clearAllDrafts()).not.toThrow();
      expect(() => clearCompanyDrafts("c1")).not.toThrow();
      expect(() => purgeExpiredDrafts()).not.toThrow();
    } finally {
      blocked.mockRestore();
    }
  });

  it("never throws when reading fails", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new DOMException("quebrado", "InvalidStateError");
    });

    expect(readDraft(draftKey("u1", "c1", "f"), 1)).toBeNull();
    expect(() => purgeExpiredDrafts()).not.toThrow();
  });
});

describe("the snapshot of the values", () => {
  it("leaves out a sensitive field inside a group and inside a list, by its path", () => {
    const { values, omitted } = draftSnapshot(
      {
        name: "Pedro",
        pix: { key: "pedro@fazenda.com.br", type: "email" },
        accounts: [{ branch: "1234", bank: "001" }, { branch: "", bank: "237" }],
      },
      ["pix.key", "accounts.0.branch", "accounts.1.branch"],
    );

    expect(JSON.stringify(values)).not.toContain("pedro@fazenda.com.br");
    expect(JSON.stringify(values)).not.toContain("1234");
    expect(values).toMatchObject({ name: "Pedro", pix: { type: "email" } });
    expect(omitted).toEqual(["pix.key", "accounts.0.branch"]);
  });

  it("names a sensitive field only when it had a value", () => {
    const { omitted } = draftSnapshot({ document: "", pix_key: null, code: undefined, file: null, tick: false }, [
      "document",
      "pix_key",
      "code",
      "file",
      "tick",
    ]);

    expect(omitted).toEqual([]);
  });

  it("keeps a sensitive field out when its path is absent from the values", () => {
    expect(draftSnapshot({ name: "Pedro" }, ["document", "bank.branch"])).toEqual({
      values: { name: "Pedro" },
      omitted: [],
    });
  });

  it("does not change the values it was given", () => {
    const values = { name: "Pedro", document: "52998224725" };

    draftSnapshot(values, ["document"]);

    expect(values).toEqual({ name: "Pedro", document: "52998224725" });
  });

  it("never keeps a file, even one the form did not mark", () => {
    const { values } = draftSnapshot({ name: "Pedro", attachment: new File(["x"], "nota.xml") }, []);

    expect(JSON.stringify(values)).not.toContain("nota.xml");
  });
});

describe("putting a draft over the defaults", () => {
  it("does not let a stored key reach the prototype of the values", () => {
    const stored: unknown = JSON.parse('{"__proto__": {"polluted": true}, "name": "Pedro"}');

    const merged = mergeDraftValues({ name: "", notes: "" }, stored);

    expect(merged).toMatchObject({ name: "Pedro", notes: "" });
    expect(({} as Record<string, unknown>).polluted).toBeUndefined();
    expect(Object.keys(merged)).toEqual(expect.arrayContaining(["name", "notes"]));
  });

  it("keeps the default of a value the draft does not hold", () => {
    expect(mergeDraftValues({ a: "x", b: { c: 1, d: 2 } }, { b: { c: 9 } })).toEqual({ a: "x", b: { c: 9, d: 2 } });
  });

  it("replaces a list as a whole", () => {
    expect(mergeDraftValues({ items: [1, 2, 3] }, { items: [4] })).toEqual({ items: [4] });
  });
});
