import { describe, expect, it, vi } from "vitest";

import { ApiError } from "@/lib/api/api-error";

import type { UploadResult } from "./import-api";
import { aRow } from "./test-fixtures";
import { FILE_LIMITS, QUEUE_TEXTS, createUploadQueue, deviceCheck, splitByCapacity } from "./upload-queue";

type Send = Parameters<typeof createUploadQueue>[1];

function file(name: string, size = 10): File {
  return new File([new Uint8Array(size)], name);
}

function deferred() {
  let resolve!: (value: UploadResult) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<UploadResult>((ok, fail) => {
    resolve = ok;
    reject = fail;
  });
  return { promise, resolve, reject };
}

const ok: UploadResult = { status: 201, row: aRow() };

describe("deviceCheck", () => {
  it("accepts the three kinds and refuses the rest with the spec's texts", () => {
    expect(deviceCheck(file("a.xml"))).toBeNull();
    expect(deviceCheck(file("a.PDF"))).toBeNull();
    expect(deviceCheck(file("a.zip"))).toBeNull();
    expect(deviceCheck(file("a.txt"))).toBe(QUEUE_TEXTS.extension);
    expect(deviceCheck(file("a.xml", 0))).toBe(QUEUE_TEXTS.empty);
    expect(deviceCheck(file("a.xml", FILE_LIMITS[".xml"].bytes + 1))).toBe("O XML passa de 1 MB.");
    expect(deviceCheck(file("a.pdf", FILE_LIMITS[".pdf"].bytes + 1))).toBe("O PDF passa de 5 MB.");
    expect(deviceCheck(file("a.zip", FILE_LIMITS[".zip"].bytes + 1))).toBe("O .zip passa de 50 MB.");
  });
});

describe("splitByCapacity", () => {
  it("keeps the first files that fit", () => {
    const files = [file("a.xml"), file("b.xml"), file("c.xml")];
    expect(splitByCapacity(files, 2)).toEqual({ kept: files.slice(0, 2), left: files.slice(2) });
    expect(splitByCapacity(files, -1)).toEqual({ kept: [], left: files });
  });
});

describe("upload queue", () => {
  it("sends at most two files at a time and starts the next as one ends", async () => {
    const calls = [deferred(), deferred(), deferred()];
    let index = 0;
    const send = vi.fn(() => calls[index++]?.promise ?? Promise.resolve(ok));
    const queue = createUploadQueue("b1", send as unknown as Send);
    queue.add([file("a.xml"), file("b.xml"), file("c.xml")]);

    expect(send).toHaveBeenCalledTimes(2);
    expect(queue.getSnapshot().running).toBe(true);
    expect(queue.getSnapshot().items.map((item) => item.status)).toEqual(["sending", "sending", "queued"]);

    calls[0]?.resolve(ok);
    await vi.waitFor(() => expect(send).toHaveBeenCalledTimes(3));
    calls[1]?.resolve(ok);
    calls[2]?.resolve(ok);
    await vi.waitFor(() => expect(queue.getSnapshot().running).toBe(false));
    expect(queue.getSnapshot().items).toEqual([]);
  });

  it("reports each stored file through onUploaded", async () => {
    const onUploaded = vi.fn();
    const queue = createUploadQueue("b1", (async () => ok) as unknown as Send);
    queue.setEvents({ onUploaded });
    queue.add([file("a.xml")]);
    await vi.waitFor(() => expect(onUploaded).toHaveBeenCalledTimes(1));
    expect(onUploaded.mock.calls[0]?.[0].result).toEqual(ok);
  });

  it("turns files the device refuses into local rows without sending them", () => {
    const send = vi.fn();
    const queue = createUploadQueue("b1", send as unknown as Send);
    queue.add([file("a.txt"), file("empty.xml", 0)]);
    expect(send).not.toHaveBeenCalled();
    expect(queue.getSnapshot().items.map((item) => [item.status, item.message, item.retryable])).toEqual([
      ["refused", QUEUE_TEXTS.extension, false],
      ["refused", QUEUE_TEXTS.empty, false],
    ]);
    expect(queue.getSnapshot().running).toBe(false);
  });

  it("marks a network failure as retryable and retries with the same Idempotency-Key", async () => {
    const send = vi
      .fn()
      .mockRejectedValueOnce(new Error("network"))
      .mockResolvedValueOnce(ok);
    const queue = createUploadQueue("b1", send as unknown as Send);
    queue.add([file("a.xml")]);
    await vi.waitFor(() => expect(queue.getSnapshot().items[0]?.status).toBe("failed"));
    const failed = queue.getSnapshot().items[0];
    expect(failed?.message).toBe(QUEUE_TEXTS.failed);
    expect(failed?.retryable).toBe(true);

    queue.retry(failed?.localId ?? "");
    await vi.waitFor(() => expect(queue.getSnapshot().items).toEqual([]));
    expect(send.mock.calls[0]?.[2]).toBe(send.mock.calls[1]?.[2]);
  });

  it("shows a 422 from the API as a refused row that cannot be retried", async () => {
    const error = new ApiError({ status: 422, code: "invalid", message: "Este arquivo não é aceito.", field: "file" });
    const queue = createUploadQueue("b1", (async () => {
      throw error;
    }) as unknown as Send);
    queue.add([file("a.xml")]);
    await vi.waitFor(() => expect(queue.getSnapshot().items[0]?.status).toBe("refused"));
    expect(queue.getSnapshot().items[0]).toMatchObject({ message: "Este arquivo não é aceito.", retryable: false });
  });

  it("stops sending further files after invoice_import_limit and resumes on retry", async () => {
    const limit = new ApiError({ status: 422, code: "invoice_import_limit", message: "Limite de 200 MB.", field: null });
    const send = vi.fn().mockRejectedValueOnce(limit).mockResolvedValue(ok);
    const queue = createUploadQueue("b1", send as unknown as Send);
    queue.add([file("a.xml"), file("b.xml"), file("c.xml")]);
    await vi.waitFor(() => expect(queue.getSnapshot().blocked).toBe("Limite de 200 MB."));
    const sent = send.mock.calls.length;
    expect(sent).toBeLessThanOrEqual(2);
    const failed = queue.getSnapshot().items.find((item) => item.status === "failed");
    queue.retry(failed?.localId ?? "");
    expect(queue.getSnapshot().blocked).toBeNull();
    await vi.waitFor(() => expect(queue.getSnapshot().running).toBe(false));
  });

  it("drops a cancelled file and the abort keeps only the refused rows", async () => {
    const pending = deferred();
    const send = vi.fn((_id: string, _file: File, _key: string, options: { signal?: AbortSignal }) => {
      options.signal?.addEventListener("abort", () => pending.reject(new DOMException("aborted", "AbortError")));
      return pending.promise;
    });
    const queue = createUploadQueue("b1", send as unknown as Send);
    queue.add([file("a.xml"), file("bad.txt")]);
    const sending = queue.getSnapshot().items.find((item) => item.status === "sending");
    queue.cancel(sending?.localId ?? "");
    await vi.waitFor(() => expect(queue.getSnapshot().items.map((item) => item.file.name)).toEqual(["bad.txt"]));
    queue.add([file("c.xml")]);
    queue.abort();
    expect(queue.getSnapshot().items.map((item) => item.file.name)).toEqual(["bad.txt"]);
  });

  it("notes the files that were left out", () => {
    const queue = createUploadQueue("b1", (async () => ok) as unknown as Send);
    queue.noteLeftOut(["x.xml"]);
    expect(queue.getSnapshot().leftOut).toEqual(["x.xml"]);
  });
});
