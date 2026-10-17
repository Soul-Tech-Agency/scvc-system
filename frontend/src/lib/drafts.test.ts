import { afterEach, describe, expect, it } from "vitest";

import {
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

const NOW = Date.parse("2026-10-17T17:32:00Z");

function aDraft(overrides: Partial<StepDraft> = {}): StepDraft {
  return {
    version: 1,
    savedAt: new Date(NOW).toISOString(),
    step: "valor",
    furthest: "valor",
    values: { name: "Pedro" },
    omitted: [],
    ...overrides,
  };
}

afterEach(() => {
  window.sessionStorage.clear();
  window.localStorage.clear();
});

describe("draftKey", () => {
  it("is one per user, company, and form, and holds a record's id in the form", () => {
    expect(draftKey("u1", "c1", "parceiro")).toBe("rascunho:u1:c1:parceiro");
    expect(draftKey("u1", "c1", "conta-para-pagamento:p9")).toBe(
      "rascunho:u1:c1:conta-para-pagamento:p9",
    );
  });
});

describe("readDraft and writeDraft", () => {
  it("keeps the draft in this tab's sessionStorage, never in localStorage", () => {
    writeDraft(draftKey("u1", "c1", "parceiro"), aDraft());

    expect(window.sessionStorage.getItem("rascunho:u1:c1:parceiro")).not.toBeNull();
    expect(window.localStorage.length).toBe(0);
    expect(readDraft("rascunho:u1:c1:parceiro", 1, NOW)).toEqual(aDraft());
  });

  it("deletes a draft of another version without a word", () => {
    writeDraft("rascunho:u1:c1:parceiro", aDraft({ version: 1 }));

    expect(readDraft("rascunho:u1:c1:parceiro", 2, NOW)).toBeNull();
    expect(window.sessionStorage.getItem("rascunho:u1:c1:parceiro")).toBeNull();
  });

  it("expires 8 hours after the last change", () => {
    writeDraft("rascunho:u1:c1:parceiro", aDraft());

    expect(readDraft("rascunho:u1:c1:parceiro", 1, NOW + DRAFT_TTL_MS)).not.toBeNull();
    expect(readDraft("rascunho:u1:c1:parceiro", 1, NOW + DRAFT_TTL_MS + 1)).toBeNull();
    expect(window.sessionStorage.getItem("rascunho:u1:c1:parceiro")).toBeNull();
  });

  it("drops what it can not read", () => {
    window.sessionStorage.setItem("rascunho:u1:c1:parceiro", "{not json");
    expect(readDraft("rascunho:u1:c1:parceiro", 1, NOW)).toBeNull();
    window.sessionStorage.setItem("rascunho:u1:c1:parceiro", JSON.stringify({ version: 1 }));
    expect(readDraft("rascunho:u1:c1:parceiro", 1, NOW)).toBeNull();
    expect(window.sessionStorage.getItem("rascunho:u1:c1:parceiro")).toBeNull();
  });

  it("removes one draft", () => {
    writeDraft("rascunho:u1:c1:parceiro", aDraft());
    removeDraft("rascunho:u1:c1:parceiro");
    expect(window.sessionStorage.length).toBe(0);
  });
});

describe("clearing drafts", () => {
  it("clears the drafts of the company that was left, and only them", () => {
    writeDraft("rascunho:u1:c1:parceiro", aDraft());
    writeDraft("rascunho:u1:c1:conta-para-pagamento:p9", aDraft());
    writeDraft("rascunho:u1:c2:parceiro", aDraft());
    window.sessionStorage.setItem("outra-coisa", "1");

    clearCompanyDrafts("c1");

    expect(window.sessionStorage.getItem("rascunho:u1:c1:parceiro")).toBeNull();
    expect(window.sessionStorage.getItem("rascunho:u1:c1:conta-para-pagamento:p9")).toBeNull();
    expect(window.sessionStorage.getItem("rascunho:u1:c2:parceiro")).not.toBeNull();
    expect(window.sessionStorage.getItem("outra-coisa")).toBe("1");
  });

  it("clears every draft of the tab on sign out", () => {
    writeDraft("rascunho:u1:c1:parceiro", aDraft());
    writeDraft("rascunho:u1:c2:parceiro", aDraft());
    window.sessionStorage.setItem("outra-coisa", "1");

    clearAllDrafts();

    expect(window.sessionStorage.length).toBe(1);
  });

  it("deletes the expired drafts when the app starts", () => {
    writeDraft("rascunho:u1:c1:velho", aDraft({ savedAt: new Date(NOW - DRAFT_TTL_MS - 1).toISOString() }));
    writeDraft("rascunho:u1:c1:novo", aDraft());
    window.sessionStorage.setItem("rascunho:u1:c1:quebrado", "x");

    purgeExpiredDrafts(NOW);

    expect(window.sessionStorage.getItem("rascunho:u1:c1:velho")).toBeNull();
    expect(window.sessionStorage.getItem("rascunho:u1:c1:quebrado")).toBeNull();
    expect(window.sessionStorage.getItem("rascunho:u1:c1:novo")).not.toBeNull();
  });
});

describe("draftSnapshot", () => {
  it("never keeps a sensitive field, and names the ones that had a value", () => {
    const snapshot = draftSnapshot(
      {
        name: "Pedro",
        document: "52998224725",
        pix: { key_type: "phone", key: "+5514999991111" },
        bank: { branch: "" },
      },
      ["document", "pix.key", "bank.branch"],
    );

    expect(snapshot.values).toEqual({ name: "Pedro", pix: { key_type: "phone" }, bank: {} });
    expect(snapshot.omitted).toEqual(["document", "pix.key"]);
    expect(JSON.stringify(snapshot.values)).not.toContain("52998224725");
  });

  it("never keeps a file, and keeps a half-typed number as empty", () => {
    const snapshot = draftSnapshot(
      { xml: new File(["<nfe/>"], "nota.xml"), amount: { invalid: "Informe um valor." }, notes: "ok" },
      [],
    );

    expect(snapshot.values).toEqual({ amount: null, notes: "ok" });
  });
});

describe("mergeDraftValues", () => {
  it("puts the kept values over the form's defaults, leaving the rest as they open", () => {
    expect(
      mergeDraftValues(
        { name: "", document: "", pix: { key_type: null, key: "" }, items: [{ id: 1 }] },
        { name: "Pedro", pix: { key_type: "phone" }, items: [] },
      ),
    ).toEqual({ name: "Pedro", document: "", pix: { key_type: "phone", key: "" }, items: [] });
  });
});
