import { act, renderHook } from "@testing-library/react";
import { describe, expect, it, onTestFinished, vi } from "vitest";

import { installAudio } from "@/test/audio";
import { otherTabChooses, otherTabSignsInAs, otherTabSignsOut } from "@/test/other-tab";

import {
  ACTIVE_COMPANY_KEY,
  SESSION_USER_KEY,
  clearActiveCompanyId,
  getActiveCompanyId,
  endSharedSession,
  setActiveCompanyId,
  shareSessionUser,
  subscribeActiveCompany,
  subscribeSessionLeft,
  useActiveCompanyId,
} from "./active-company";
import { DRAFT_PREFIX, draftKey } from "./drafts";
import { soundFor } from "./notice-sound";
import { allowNoticeTones } from "./notice-tones";

const PENDING_KEY = "chave_envio:company-1:u1:/titles:payable";
const draftsInTab = () => Object.keys(window.sessionStorage).filter((key) => key.startsWith(DRAFT_PREFIX));

async function reloaded({ listening = false } = {}) {
  const added = [window, document].map((target) => ({ target, spy: vi.spyOn(target, "addEventListener") }));
  vi.resetModules();
  const tab = await import("./active-company");
  for (const { target, spy } of added) {
    const calls = [...spy.mock.calls];
    spy.mockRestore();
    const stop = () => {
      for (const [type, listener] of calls) target.removeEventListener(type, listener);
    };
    if (listening) onTestFinished(stop);
    else stop();
  }
  return tab;
}

describe("active company", () => {
  it("is null when none was chosen", () => {
    expect(getActiveCompanyId()).toBeNull();
  });

  it("is kept in localStorage under active_company_id", () => {
    setActiveCompanyId("company-1");

    expect(window.localStorage.getItem(ACTIVE_COMPANY_KEY)).toBe("company-1");
    expect(getActiveCompanyId()).toBe("company-1");
  });

  it("is removed by clear", () => {
    setActiveCompanyId("company-1");

    clearActiveCompanyId();

    expect(getActiveCompanyId()).toBeNull();
  });

  it("reads null when the storage is unavailable", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("SecurityError");
    });

    expect(getActiveCompanyId()).toBeNull();
  });
});

describe("active company subscription", () => {
  it("tells subscribers when the company is set or cleared", () => {
    const listener = vi.fn();
    const unsubscribe = subscribeActiveCompany(listener);

    setActiveCompanyId("company-1");
    clearActiveCompanyId();
    unsubscribe();
    setActiveCompanyId("company-2");

    expect(listener).toHaveBeenCalledTimes(2);
  });

  it("ignores the company another tab chooses while this one has its own", () => {
    setActiveCompanyId("company-1");
    const listener = vi.fn();
    const unsubscribe = subscribeActiveCompany(listener);

    otherTabChooses("company-2");
    window.dispatchEvent(new StorageEvent("storage", { key: "other", newValue: "x" }));
    unsubscribe();

    expect(getActiveCompanyId()).toBe("company-1");
    expect(listener).not.toHaveBeenCalled();
  });

  it("takes the company another tab chooses while this one has none", () => {
    const listener = vi.fn();
    const unsubscribe = subscribeActiveCompany(listener);

    otherTabChooses("company-2");
    unsubscribe();

    expect(getActiveCompanyId()).toBe("company-2");
    expect(listener).toHaveBeenCalledTimes(1);
  });

  it("clears the drafts of the company that was left, keeping the others", () => {
    setActiveCompanyId("company-1");
    window.sessionStorage.setItem(draftKey("u1", "company-1", "parceiro"), "{}");
    window.sessionStorage.setItem(draftKey("u1", "company-2", "parceiro"), "{}");

    setActiveCompanyId("company-1");
    expect(draftsInTab()).toHaveLength(2);

    setActiveCompanyId("company-2");
    expect(window.sessionStorage.getItem(draftKey("u1", "company-1", "parceiro"))).toBeNull();
    expect(window.sessionStorage.getItem(draftKey("u1", "company-2", "parceiro"))).toBe("{}");

    clearActiveCompanyId();
    expect(draftsInTab()).toEqual([]);
  });

  it("keeps the drafts of this tab when another tab changes the company", () => {
    setActiveCompanyId("company-1");
    window.sessionStorage.setItem(draftKey("u1", "company-1", "parceiro"), "{}");

    otherTabChooses("company-2");

    expect(window.sessionStorage.getItem(draftKey("u1", "company-1", "parceiro"))).toBe("{}");
  });

  it("re-renders the components that read it", () => {
    const { result } = renderHook(() => useActiveCompanyId());
    expect(result.current).toBeNull();

    act(() => setActiveCompanyId("company-9"));

    expect(result.current).toBe("company-9");
  });
});

describe("the company of this tab", () => {
  it("survives a reload after another tab chose another company", async () => {
    setActiveCompanyId("company-1");
    otherTabChooses("company-2");

    const tab = await reloaded();

    expect(tab.getActiveCompanyId()).toBe("company-1");
  });

  it("survives a reload when it was taken from another tab and never chosen here", async () => {
    window.localStorage.setItem(ACTIVE_COMPANY_KEY, "company-1");
    expect(getActiveCompanyId()).toBe("company-1");
    otherTabChooses("company-2");

    const tab = await reloaded();

    expect(tab.getActiveCompanyId()).toBe("company-1");
  });

  it("survives a reload when another tab chooses before the first read here", async () => {
    setActiveCompanyId("company-1");

    const tab = await reloaded({ listening: true });
    otherTabChooses("company-2");

    expect(tab.getActiveCompanyId()).toBe("company-1");
    expect(window.sessionStorage.getItem(ACTIVE_COMPANY_KEY)).toBe("company-1");
  });

  it("stays without a company after losing it, whatever another tab chooses", async () => {
    setActiveCompanyId("company-1");
    clearActiveCompanyId();

    otherTabChooses("company-2");
    expect(getActiveCompanyId()).toBeNull();

    const tab = await reloaded({ listening: true });
    otherTabChooses("company-3");
    expect(tab.getActiveCompanyId()).toBeNull();
  });

  it("opens a new tab on the company of the tab that last had the focus", async () => {
    shareSessionUser("u1");
    setActiveCompanyId("company-1");
    otherTabChooses("company-2");
    window.dispatchEvent(new Event("focus"));
    expect(window.localStorage.getItem(ACTIVE_COMPANY_KEY)).toBe("company-1");

    window.sessionStorage.clear();
    const tab = await reloaded();

    expect(tab.getActiveCompanyId()).toBe("company-1");
  });

  it("works from memory when the storage is blocked", () => {
    for (const method of ["getItem", "setItem", "removeItem"] as const) {
      vi.spyOn(Storage.prototype, method).mockImplementation(() => {
        throw new Error("SecurityError");
      });
    }

    setActiveCompanyId("company-1");
    shareSessionUser("u1");
    window.dispatchEvent(new Event("focus"));
    expect(getActiveCompanyId()).toBe("company-1");

    clearActiveCompanyId();
    expect(getActiveCompanyId()).toBeNull();
  });

  it("is left without touching the one the other tabs open", async () => {
    shareSessionUser("u1");
    setActiveCompanyId("company-1");
    otherTabChooses("company-2");

    clearActiveCompanyId();
    window.dispatchEvent(new Event("focus"));

    expect(getActiveCompanyId()).toBeNull();
    expect(window.localStorage.getItem(ACTIVE_COMPANY_KEY)).toBe("company-2");
    expect((await reloaded()).getActiveCompanyId()).toBeNull();
  });
});

describe("the session shared by the tabs", () => {
  function inSession() {
    shareSessionUser("u1");
    setActiveCompanyId("company-1");
    window.sessionStorage.setItem(draftKey("u1", "company-1", "parceiro"), "{}");
    window.sessionStorage.setItem(draftKey("u1", "company-2", "parceiro"), "{}");
    window.sessionStorage.setItem(PENDING_KEY, "k1");
    const left = vi.fn();
    return { left, unsubscribe: subscribeSessionLeft(left) };
  }

  it("ends here when another tab signs out", () => {
    const { left, unsubscribe } = inSession();

    otherTabSignsOut();
    unsubscribe();

    expect(getActiveCompanyId()).toBeNull();
    expect(draftsInTab()).toEqual([]);
    expect(window.sessionStorage.getItem(PENDING_KEY)).toBeNull();
    expect(left).toHaveBeenCalledTimes(1);
  });

  it("ends here when the storage is cleared", () => {
    const { left, unsubscribe } = inSession();

    window.localStorage.clear();
    window.dispatchEvent(new StorageEvent("storage", { key: null }));
    unsubscribe();

    expect(getActiveCompanyId()).toBeNull();
    expect(left).toHaveBeenCalledTimes(1);
  });

  it("ends here when another user signs in, with no sign-out in between", () => {
    const { left, unsubscribe } = inSession();
    otherTabChooses("company-9");

    otherTabSignsInAs("u2");
    unsubscribe();

    expect(getActiveCompanyId()).toBe("company-9");
    expect(draftsInTab()).toEqual([]);
    expect(window.sessionStorage.getItem(PENDING_KEY)).toBeNull();
    expect(left).toHaveBeenCalledTimes(1);
  });

  it("ends on the focus when the tab missed the other user signing in", () => {
    const { left, unsubscribe } = inSession();
    window.localStorage.setItem(SESSION_USER_KEY, "u2");
    window.localStorage.setItem(ACTIVE_COMPANY_KEY, "company-9");

    window.dispatchEvent(new Event("focus"));
    unsubscribe();

    expect(getActiveCompanyId()).toBe("company-9");
    expect(window.localStorage.getItem(ACTIVE_COMPANY_KEY)).toBe("company-9");
    expect(left).toHaveBeenCalledTimes(1);
  });

  it("writes nothing on the focus when the tab missed the sign-out", () => {
    const { left, unsubscribe } = inSession();
    window.localStorage.clear();

    window.dispatchEvent(new Event("focus"));
    unsubscribe();

    expect(window.localStorage.length).toBe(0);
    expect(left).not.toHaveBeenCalled();
  });

  it("goes on with its company and drafts when the same user signs in again", () => {
    const { left, unsubscribe } = inSession();

    otherTabSignsInAs("u1");
    window.dispatchEvent(new Event("focus"));
    unsubscribe();

    expect(getActiveCompanyId()).toBe("company-1");
    expect(draftsInTab()).toHaveLength(2);
    expect(window.sessionStorage.getItem(PENDING_KEY)).toBe("k1");
    expect(left).not.toHaveBeenCalled();
  });

  describe("after the page is loaded again on the sign-in", () => {
    it("ends here when another member signs in, going on with the company chosen on entering", async () => {
      inSession().unsubscribe();
      const tab = await reloaded();

      tab.setActiveCompanyId("company-9");
      tab.shareSessionUser("u2");

      expect(draftsInTab()).toEqual([]);
      expect(window.sessionStorage.getItem(PENDING_KEY)).toBeNull();
      expect(tab.getActiveCompanyId()).toBe("company-9");
    });

    it("goes on with the drafts and the pending key when the same member signs in", async () => {
      inSession().unsubscribe();
      const tab = await reloaded();

      tab.setActiveCompanyId("company-1");
      tab.shareSessionUser("u1");

      expect(draftsInTab()).toHaveLength(2);
      expect(window.sessionStorage.getItem(PENDING_KEY)).toBe("k1");
    });

    it.each([
      ["another member", "u2", 0, null],
      ["the same member", "u1", 2, "k1"],
    ])("knows when %s signs in in another tab", async (_name, user, drafts, key) => {
      inSession().unsubscribe();
      await reloaded({ listening: true });

      otherTabSignsInAs(user);

      expect(draftsInTab()).toHaveLength(drafts);
      expect(window.sessionStorage.getItem(PENDING_KEY)).toBe(key);
    });
  });

  it("leaves nothing of the session behind when it ends in this tab", () => {
    const { unsubscribe } = inSession();

    endSharedSession();
    unsubscribe();

    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
    expect(getActiveCompanyId()).toBeNull();
  });
});

describe("the notices that already rang in this tab", () => {
  it("are forgotten when the company changes and when the session ends", async () => {
    const { tones } = installAudio();
    await allowNoticeTones();
    setActiveCompanyId("company-1");
    const at = Date.now();
    const ring = async (times: number) => {
      soundFor([{ key: "company-1:tickets:t1", count: 1, tone: "urgent", lowerAt: at - 1_000, at }]);
      await vi.waitFor(() => expect(tones).toHaveLength(times));
    };

    await ring(1);
    setActiveCompanyId("company-2");
    await ring(2);
    endSharedSession();
    await ring(3);
  });
});
