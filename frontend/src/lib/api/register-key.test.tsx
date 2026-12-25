import { renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { aCompany } from "@/test/factories";

import { ApiError, networkError } from "./api-error";
import {
  KEY_LIFE_MS,
  LOST_ANSWER_CODE,
  LOST_ANSWER_MESSAGE,
  OLD_ATTEMPT_CODE,
  REGISTER_KEY_ERRORS,
  forgetRegisterKeys,
  useRegisterKey,
} from "./register-key";

const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

function keyFor({ company = "c1", user = "u1", path = "/titles", form }: { company?: string; user?: string; path?: string; form?: string } = {}) {
  const wrapper = ({ children }: { children: ReactNode }) => (
    <ActiveCompanyProvider
      value={{ company: aCompany({ id: company }), membership: { member_id: "m1", role: "owner", permissions: [] }, userId: user }}
    >
      {children}
    </ActiveCompanyProvider>
  );
  return renderHook(() => useRegisterKey(path, form), { wrapper }).result.current;
}

function refused(status: number, code = "invalid") {
  return new ApiError({ status, code, message: "Recusado." });
}

async function sendAndGet(register: ReturnType<typeof keyFor>, error?: unknown): Promise<string> {
  let used = "";
  await register
    .send(async (key) => {
      used = key;
      if (error) throw error;
    })
    .catch(() => undefined);
  return used;
}

type Ending = "saved" | "lost" | "refused";

function start() {
  let used = "";
  let resolve: () => void = () => undefined;
  let reject: (error: unknown) => void = () => undefined;
  const sent = keyFor()
    .send((key) => {
      used = key;
      return new Promise<void>((onSaved, onError) => {
        resolve = onSaved;
        reject = onError;
      });
    })
    .then(
      () => ({ code: null }),
      (error: ApiError) => ({ code: error.code }),
    );
  return {
    key: used,
    end(ending: Ending) {
      if (ending === "saved") resolve();
      else reject(ending === "lost" ? networkError() : refused(422));
      return sent;
    },
  };
}

describe("useRegisterKey", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    keyFor().renew();
  });

  describe("a pending key that may be older than the server's", () => {
    const NAME = "chave_envio:c1:u1:/titles";

    afterEach(() => vi.useRealTimers());

    async function loseAndWait(milliseconds: number) {
      vi.useFakeTimers({ toFake: ["Date"] });
      vi.setSystemTime("2026-12-01T12:00:00Z");
      const lost = await sendAndGet(keyFor(), networkError());
      vi.setSystemTime(Date.now() + milliseconds);
      return lost;
    }

    async function isRefusedWithoutSending() {
      const request = vi.fn(async () => undefined);
      await expect(keyFor().send(request)).rejects.toMatchObject({ code: OLD_ATTEMPT_CODE });
      expect(request).not.toHaveBeenCalled();
    }

    it("still goes again at 6 days", async () => {
      const lost = await loseAndWait(KEY_LIFE_MS);
      expect(await sendAndGet(keyFor())).toBe(lost);
    });

    it("isn't sent past 6 days, however often it is tried, until it is renewed", async () => {
      const lost = await loseAndWait(KEY_LIFE_MS + 1);
      await isRefusedWithoutSending();
      await isRefusedWithoutSending();
      keyFor().renew();
      const renewed = await sendAndGet(keyFor());
      expect(renewed).toMatch(UUID);
      expect(renewed).not.toBe(lost);
    });

    it("counts from the first time the key was sent", async () => {
      const lost = await loseAndWait(KEY_LIFE_MS - 1);
      expect(await sendAndGet(keyFor(), networkError())).toBe(lost);
      vi.setSystemTime(Date.now() + 2);
      await isRefusedWithoutSending();
    });

    it("goes again when the clock was set back a little, and not when it was set back by days", async () => {
      const lost = await loseAndWait(-60_000);
      expect(await sendAndGet(keyFor(), networkError())).toBe(lost);
      vi.setSystemTime(Date.now() - KEY_LIFE_MS);
      await isRefusedWithoutSending();
    });

    it("isn't sent when it was stored without a time", async () => {
      window.sessionStorage.setItem(NAME, "01960000-0000-4000-8000-000000000001");
      await isRefusedWithoutSending();
    });

    it("isn't sent past 6 days when the storage is refused", async () => {
      vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
        throw new DOMException("full", "QuotaExceededError");
      });
      await loseAndWait(KEY_LIFE_MS + 1);
      await isRefusedWithoutSending();
    });
  });

  it("stores the key under the company, the member and the path before sending", async () => {
    let stored: string | null = null;
    let used = "";
    await keyFor().send(async (key) => {
      used = key;
      stored = window.sessionStorage.getItem("chave_envio:c1:u1:/titles");
    });

    expect(used).toMatch(UUID);
    expect(stored).toMatch(new RegExp(`^${used}@\\d+$`));
    expect(window.sessionStorage).toHaveLength(0);
  });

  it.each([
    ["no response", networkError()],
    ["a 408", refused(408)],
    ["a 500", refused(500)],
    ["a 503", refused(503)],
    ["an answer cut in the middle", new TypeError("terminated")],
  ])("keeps the key after %s and says the answer was lost", async (_name, error) => {
    let first = "";
    await expect(
      keyFor().send(async (key) => {
        first = key;
        throw error;
      }),
    ).rejects.toMatchObject({ code: LOST_ANSWER_CODE, message: LOST_ANSWER_MESSAGE });

    expect(await sendAndGet(keyFor())).toBe(first);
    expect(await sendAndGet(keyFor())).not.toBe(first);
  });

  it("separates the companies, the members, the paths and the forms", async () => {
    const lost = await sendAndGet(keyFor(), networkError());

    expect(await sendAndGet(keyFor({ company: "c2" }))).not.toBe(lost);
    expect(await sendAndGet(keyFor({ user: "u2" }))).not.toBe(lost);
    expect(await sendAndGet(keyFor({ path: "/transactions" }))).not.toBe(lost);
    expect(await sendAndGet(keyFor({ form: "receivable" }))).not.toBe(lost);
    expect(await sendAndGet(keyFor())).toBe(lost);
  });

  it("passes a refusal on unchanged and takes a new key after it", async () => {
    const error = refused(422);
    await expect(keyFor().send(() => Promise.reject(error))).rejects.toBe(error);
    expect(window.sessionStorage).toHaveLength(0);
  });

  it.each([401, 403, 422, 429])("keeps the key of a lost answer through a %s", async (status) => {
    const lost = await sendAndGet(keyFor(), networkError());

    expect(await sendAndGet(keyFor(), refused(status))).toBe(lost);
    expect(await sendAndGet(keyFor())).toBe(lost);
  });

  it("takes a new key when asked to", async () => {
    const lost = await sendAndGet(keyFor(), networkError());
    keyFor().renew();

    expect(await sendAndGet(keyFor())).not.toBe(lost);
  });

  describe("two requests with the same key at once", () => {
    const SAME = "the same key";
    const NEW = "a new key";

    it.each<[string, Ending, string, Ending, string]>([
      ["A", "saved", "B", "saved", NEW],
      ["B", "saved", "A", "saved", NEW],
      ["A", "saved", "B", "lost", SAME],
      ["B", "lost", "A", "saved", SAME],
      ["A", "lost", "B", "saved", SAME],
      ["B", "saved", "A", "lost", SAME],
      ["A", "lost", "B", "lost", SAME],
      ["B", "lost", "A", "lost", SAME],
      ["A", "saved", "B", "refused", SAME],
      ["B", "refused", "A", "saved", SAME],
      ["A", "refused", "B", "saved", NEW],
      ["B", "saved", "A", "refused", NEW],
      ["A", "refused", "B", "lost", SAME],
      ["B", "lost", "A", "refused", SAME],
      ["A", "lost", "B", "refused", SAME],
      ["B", "refused", "A", "lost", SAME],
      ["A", "refused", "B", "refused", SAME],
      ["B", "refused", "A", "refused", SAME],
    ])("%s %s, then %s %s: the next one takes %s", async (first, firstEnding, _second, secondEnding, next) => {
      const a = start();
      const b = start();
      expect(b.key).toBe(a.key);
      const [one, two] = first === "A" ? [a, b] : [b, a];
      await one.end(firstEnding);
      await two.end(secondEnding);

      expect((await sendAndGet(keyFor())) === a.key ? SAME : NEW).toBe(next);
      expect(await sendAndGet(keyFor())).not.toBe(a.key);
    });

    it("gives the same key to a third one sent before the second ends", async () => {
      const a = start();
      const b = start();
      await a.end("saved");
      const c = start();
      expect(c.key).toBe(a.key);
      await b.end("lost");
      await c.end("saved");

      expect(await sendAndGet(keyFor())).toBe(a.key);
    });
  });

  describe("a new key asked for while the older request is still going", () => {
    it.each<Ending>(["saved", "refused", "lost"])("keeps the newer pending key when the older ends %s", async (ending) => {
      const older = start();
      keyFor().renew();
      const newer = await sendAndGet(keyFor(), networkError());
      await older.end(ending);

      expect(newer).not.toBe(older.key);
      expect(await sendAndGet(keyFor())).toBe(newer);
    });

    it("does not bring the older key back, nor ask to send again, when its answer is lost", async () => {
      const older = start();
      keyFor().renew();
      await sendAndGet(keyFor());

      expect(REGISTER_KEY_ERRORS).toHaveProperty([String((await older.end("lost")).code)], "none");
      expect(await sendAndGet(keyFor())).not.toBe(older.key);
    });
  });

  it("leaves no key of any company or form when the session is left, also when an answer is lost later", async () => {
    await sendAndGet(keyFor({ company: "c2", form: "payable" }), networkError());
    window.sessionStorage.setItem("other", "kept");
    const sending = start();

    forgetRegisterKeys();

    expect(REGISTER_KEY_ERRORS).toHaveProperty([String((await sending.end("lost")).code)], "none");
    expect(Object.keys(window.sessionStorage)).toEqual(["other"]);
    window.sessionStorage.removeItem("other");
    expect(await sendAndGet(keyFor())).not.toBe(sending.key);
  });

  it("forgets the key kept in memory when the session is left", async () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new DOMException("full", "QuotaExceededError");
    });
    const lost = await sendAndGet(keyFor(), networkError());

    forgetRegisterKeys();

    expect(await sendAndGet(keyFor())).not.toBe(lost);
  });

  it("keeps the key in memory when the storage is full", async () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new DOMException("full", "QuotaExceededError");
    });
    const lost = await sendAndGet(keyFor(), networkError());

    expect(lost).toMatch(UUID);
    expect(await sendAndGet(keyFor())).toBe(lost);
    expect(await sendAndGet(keyFor())).not.toBe(lost);
  });

  it("keeps the key in memory when the storage is refused", async () => {
    vi.spyOn(window, "sessionStorage", "get").mockImplementation(() => {
      throw new DOMException("denied", "SecurityError");
    });
    const lost = await sendAndGet(keyFor(), networkError());

    expect(lost).toMatch(UUID);
    expect(await sendAndGet(keyFor())).toBe(lost);
    expect(await sendAndGet(keyFor())).not.toBe(lost);
  });
});
