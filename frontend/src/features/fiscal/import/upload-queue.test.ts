import { HttpResponse, http as rawHttp } from "msw";
import { describe, expect, it, vi } from "vitest";

import { endSharedSession } from "@/lib/active-company";
import { ApiError, networkError } from "@/lib/api/api-error";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { uploadFile, type UploadResult } from "./import-api";
import { aRow } from "./test-fixtures";
import { FILE_LIMITS, QUEUE_TEXTS, createUploadQueue, deviceCheck, queueFor, splitByCapacity } from "./upload-queue";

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

describe("queueFor", () => {
  it("keeps the queue of a batch in the session, and starts another after Sair", () => {
    const first = queueFor("b1");
    expect(queueFor("b1")).toBe(first);

    endSharedSession();

    expect(queueFor("b1")).not.toBe(first);
    expect(queueFor("b1").getSnapshot()).toMatchObject({ items: [], running: false });
  });
});

describe("upload errors", () => {
  const failWith = async (error: unknown) => {
    const queue = createUploadQueue("b1", (async () => {
      throw error;
    }) as unknown as Send);
    const events = { onSessionEnded: vi.fn(), onBatchClosed: vi.fn() };
    queue.setEvents(events);
    queue.add([file("a.xml")]);
    await vi.waitFor(() => expect(queue.getSnapshot().running).toBe(false));
    return { item: queue.getSnapshot().items[0], snapshot: queue.getSnapshot(), events };
  };

  it("401 ends the session: the shell is told, the queue stops", async () => {
    const { item, snapshot, events } = await failWith(new ApiError({ status: 401, code: "unauthenticated", message: "Sua sessão terminou.", field: null }));
    expect(item?.message).toBe("Sua sessão terminou.");
    expect(snapshot.blocked).toBe("Sua sessão terminou.");
    expect(events.onSessionEnded).toHaveBeenCalledTimes(1);
  });

  it("403 is refused with the server's message and cannot be retried", async () => {
    const { item, events } = await failWith(new ApiError({ status: 403, code: "forbidden", message: "Você não tem permissão.", field: null }));
    expect(item).toMatchObject({ status: "refused", retryable: false, message: "Você não tem permissão." });
    expect(events.onSessionEnded).not.toHaveBeenCalled();
  });

  it("409 closed or in progress stops the queue and tells the page to read the batch again", async () => {
    const { item, snapshot, events } = await failWith(new ApiError({ status: 409, code: "invoice_import_closed", message: "Este lote já foi fechado.", field: null }));
    expect(item).toMatchObject({ status: "refused", retryable: false });
    expect(snapshot.blocked).toBe("Este lote já foi fechado.");
    expect(events.onBatchClosed).toHaveBeenCalledTimes(1);
  });

  it("other 409 (key reused) is terminal", async () => {
    const { item } = await failWith(new ApiError({ status: 409, code: "idempotency_key_reused", message: "Esta chave já foi usada.", field: null }));
    expect(item).toMatchObject({ status: "refused", retryable: false, message: "Esta chave já foi usada." });
  });

  it("network and 5xx can be retried", async () => {
    const failed = await failWith(new ApiError({ status: 502, code: "internal", message: "x", field: null }));
    expect(failed.item).toMatchObject({ status: "failed", retryable: true, message: QUEUE_TEXTS.failed });
    const cut = await failWith(networkError("x"));
    expect(cut.item).toMatchObject({ status: "failed", retryable: true, message: "x" });
  });

  it("says the upload was cut when the connection drops", async () => {
    server.use(rawHttp.post(`${API_URL}/invoice-imports/b1/files`, () => HttpResponse.error()));
    await expect(uploadFile("b1", file("a.xml"), "key")).rejects.toMatchObject({
      status: 0,
      code: "network",
      message: "O envio foi interrompido. Verifique a conexão e envie o arquivo de novo.",
    });
  });

  it.each([
    ["is stored", 201, "onload"],
    ["is refused", 422, "onload"],
    ["is cut", 0, "onerror"],
  ] as const)("tells nothing after Sair when an upload %s", async (_name, status, event) => {
    const request = {
      status,
      responseText: JSON.stringify({ data: aRow() }),
      upload: {},
      open: vi.fn(),
      setRequestHeader: vi.fn(),
      getResponseHeader: () => null,
      send: vi.fn(),
      onload: () => undefined,
      onerror: () => undefined,
    };
    vi.stubGlobal("XMLHttpRequest", function XMLHttpRequest() {
      return request;
    });
    const told = vi.fn();
    void uploadFile("b1", file("a.xml"), "key").then(told, told);
    vi.unstubAllGlobals();
    expect(request.send).toHaveBeenCalledTimes(1);

    endSharedSession();
    request[event]();
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(told).not.toHaveBeenCalled();
  });

  it.each([
    ["401", new ApiError({ status: 401, code: "unauthenticated", message: "Sua sessão terminou.", field: null })],
    ["409 closed", new ApiError({ status: 409, code: "invoice_import_closed", message: "Este lote já foi fechado.", field: null })],
  ])("%s with several files: nothing stays queued and a new add() sends again", async (_name, error) => {
    const send = vi.fn().mockRejectedValueOnce(error).mockRejectedValueOnce(error).mockResolvedValue(ok);
    const queue = createUploadQueue("b1", send as unknown as Send);
    queue.add([file("a.xml"), file("b.xml"), file("c.xml"), file("d.xml")]);
    await vi.waitFor(() => expect(queue.getSnapshot().running).toBe(false));
    const stopped = queue.getSnapshot();
    expect(stopped.blocked).toBe(error.message);
    expect(stopped.items).toHaveLength(4);
    expect(stopped.items.every((item) => item.status !== "queued" && item.retryable === (error.status === 401))).toBe(true);
    expect(send).toHaveBeenCalledTimes(2);

    queue.add([file("e.xml")]);
    await vi.waitFor(() => expect(send).toHaveBeenCalledTimes(3));
    await vi.waitFor(() => expect(queue.getSnapshot().running).toBe(false));
    expect(queue.getSnapshot().blocked).toBeNull();
    expect(queue.getSnapshot().items.some((item) => item.file.name === "e.xml")).toBe(false);
  });

  it("401 with several files: after the same person signs in, each one is sent again with its key", async () => {
    const ended = new ApiError({ status: 401, code: "unauthenticated", message: "Sua sessão terminou.", field: null });
    const send = vi.fn().mockRejectedValueOnce(ended).mockRejectedValueOnce(ended).mockResolvedValue(ok);
    const queue = createUploadQueue("b1", send as unknown as Send);
    queue.add([file("a.xml"), file("b.xml"), file("c.xml")]);
    await vi.waitFor(() => expect(queue.getSnapshot().running).toBe(false));
    const stopped = queue.getSnapshot().items;
    expect(stopped.map((item) => [item.status, item.retryable])).toEqual([["failed", true], ["failed", true], ["failed", true]]);

    for (const item of stopped) queue.retry(item.localId);
    await vi.waitFor(() => expect(queue.getSnapshot()).toMatchObject({ items: [], blocked: null }));
    expect(send.mock.calls.slice(2).map((call) => call[2])).toEqual(stopped.map((item) => item.idempotencyKey));
  });

  it("422 limit with several files: queued ones are released as retryable, retry sends again", async () => {
    const limit = new ApiError({ status: 422, code: "invoice_import_limit", message: "O lote passa de 100 arquivos.", field: null });
    const send = vi.fn().mockRejectedValueOnce(limit).mockRejectedValueOnce(limit).mockResolvedValue(ok);
    const queue = createUploadQueue("b1", send as unknown as Send);
    queue.add([file("a.xml"), file("b.xml"), file("c.xml"), file("d.xml")]);
    await vi.waitFor(() => expect(queue.getSnapshot().running).toBe(false));
    const stopped = queue.getSnapshot();
    expect(stopped.items.every((item) => item.status === "failed" && item.retryable)).toBe(true);
    expect(send).toHaveBeenCalledTimes(2);
    const target = stopped.items[0];
    if (!target) throw new Error("no item");
    queue.retry(target.localId);
    await vi.waitFor(() => expect(queue.getSnapshot().items.some((item) => item.localId === target.localId)).toBe(false));
    expect(queue.getSnapshot().blocked).toBeNull();
  });
});
