import { renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { aCompany } from "@/test/factories";

import { ApiError, networkError } from "./api-error";
import { LOST_ANSWER_CODE, LOST_ANSWER_MESSAGE, useRegisterKey } from "./register-key";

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

describe("useRegisterKey", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    keyFor().renew();
  });

  it("stores the key under the company, the member and the path before sending", async () => {
    let stored: string | null = null;
    let used = "";
    await keyFor().send(async (key) => {
      used = key;
      stored = window.sessionStorage.getItem("chave_envio:c1:u1:/titles");
    });

    expect(used).toMatch(UUID);
    expect(stored).toBe(used);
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

  it("leaves a newer key alone when an older request is answered late", async () => {
    let answer: () => void = () => undefined;
    const late = keyFor().send(() => new Promise<void>((resolve) => (answer = resolve)));
    keyFor().renew();
    const newer = await sendAndGet(keyFor(), networkError());
    answer();
    await late;

    expect(await sendAndGet(keyFor())).toBe(newer);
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
