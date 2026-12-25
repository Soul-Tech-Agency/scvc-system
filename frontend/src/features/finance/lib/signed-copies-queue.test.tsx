import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ApiError } from "@/lib/api/api-error";

import { sendContractAttachment } from "../api/contract-attachments";
import { anAttachment } from "../test/signed-copies";
import {
  BUSY_MAX_RETRIES,
  BUSY_RETRY_DELAY_MS,
  MAX_CONCURRENT_SENDS,
  useSignedCopiesQueue,
} from "./signed-copies-queue";

vi.mock("../api/contract-attachments", () => ({ sendContractAttachment: vi.fn() }));
vi.mock("@/lib/media", async (original) => ({
  ...(await original<typeof import("@/lib/media")>()),
  reducePhoto: async () => new File(["jpeg"], "foto.jpg", { type: "image/jpeg" }),
}));

const send = vi.mocked(sendContractAttachment);

function pdf(name: string) {
  return new File(["%PDF-1.4"], name, { type: "application/pdf" });
}

function busy() {
  return new ApiError({ status: 503, code: "busy", message: "Muitos arquivos sendo enviados agora." });
}

function setup() {
  const onSent = vi.fn();
  const hook = renderHook(() => useSignedCopiesQueue({ contractId: "c1", onSent }));
  return { ...hook, onSent };
}

function statuses(result: { current: ReturnType<typeof useSignedCopiesQueue> }) {
  return result.current.items.map((item) => item.status);
}

describe("useSignedCopiesQueue", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    send.mockReset();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it("sends at most two files at once and starts the next when one ends", async () => {
    const resolvers: Array<() => void> = [];
    send.mockImplementation(
      () =>
        new Promise((resolve) => {
          resolvers.push(() => resolve(anAttachment()));
        }),
    );
    const { result } = setup();

    act(() => result.current.add([pdf("a.pdf"), pdf("b.pdf"), pdf("c.pdf")]));
    act(() => result.current.send());

    expect(MAX_CONCURRENT_SENDS).toBe(2);
    expect(send).toHaveBeenCalledTimes(2);
    expect(statuses(result)).toEqual(["sending", "sending", "waiting"]);

    await act(async () => {
      resolvers[0]();
    });
    expect(send).toHaveBeenCalledTimes(3);
  });

  it("keeps a reduced photo's own name, as a JPEG", async () => {
    send.mockResolvedValue(anAttachment());
    const { result } = setup();

    await act(async () => result.current.add([new File(["png"], "contrato assinado.png", { type: "image/png" })]));
    await act(async () => result.current.send());

    expect(send.mock.calls[0][1]).toMatchObject({ name: "contrato assinado.jpg", type: "image/jpeg" });
  });

  it("puts a busy file back to waiting and retries after 5 s, then fails after the retries", async () => {
    send.mockRejectedValue(busy());
    const { result } = setup();

    act(() => result.current.add([pdf("a.pdf")]));
    act(() => result.current.send());
    await act(async () => {});
    expect(send).toHaveBeenCalledTimes(1);
    expect(statuses(result)).toEqual(["waiting"]);

    await act(async () => {
      vi.advanceTimersByTime(BUSY_RETRY_DELAY_MS - 1);
    });
    expect(send).toHaveBeenCalledTimes(1);

    for (let retry = 1; retry <= BUSY_MAX_RETRIES; retry += 1) {
      await act(async () => {
        vi.advanceTimersByTime(BUSY_RETRY_DELAY_MS);
      });
      await act(async () => {});
      expect(send).toHaveBeenCalledTimes(retry + 1);
    }

    expect(statuses(result)).toEqual(["failed"]);
    expect(result.current.items[0].canResend).toBe(true);
    expect(result.current.items[0].message).toBe("Muitos arquivos sendo enviados agora.");
  });

  it("aborts what is in flight on clear and on unmount, and never reports them sent", async () => {
    const signals: AbortSignal[] = [];
    send.mockImplementation((_id, _file, options) => {
      if (options?.signal) signals.push(options.signal);
      return new Promise(() => undefined);
    });
    const { result, unmount, onSent } = setup();

    act(() => result.current.add([pdf("a.pdf"), pdf("b.pdf")]));
    act(() => result.current.send());
    expect(signals).toHaveLength(2);

    act(() => result.current.clear());
    expect(signals.every((signal) => signal.aborted)).toBe(true);
    expect(result.current.items).toEqual([]);

    act(() => result.current.add([pdf("c.pdf")]));
    act(() => result.current.send());
    expect(signals).toHaveLength(3);
    unmount();
    expect(signals[2].aborted).toBe(true);
    expect(onSent).not.toHaveBeenCalled();
  });
});
