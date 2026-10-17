import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { clearActiveCompanyId } from "@/lib/active-company";
import { closeSessionGate, isSessionGateClosed, openSessionGate } from "@/lib/session-gate";

import { ApiError } from "./api-error";
import { uploadWithProgress } from "./upload";

type ProgressListener = (event: ProgressEvent) => void;

class FakeRequest {
  static all: FakeRequest[] = [];
  method = "";
  url = "";
  withCredentials = false;
  timeout = 0;
  headers: Record<string, string> = {};
  body: FormData | null = null;
  status = 0;
  responseText = "";
  responseHeaders: Record<string, string> = {};
  upload: { onprogress: ProgressListener | null } = { onprogress: null };
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  ontimeout: (() => void) | null = null;
  onabort: (() => void) | null = null;
  abortCalls = 0;

  constructor() {
    FakeRequest.all.push(this);
  }

  open(method: string, url: string) {
    this.method = method;
    this.url = url;
  }

  setRequestHeader(name: string, value: string) {
    this.headers[name] = value;
  }

  getResponseHeader(name: string) {
    return this.responseHeaders[name] ?? null;
  }

  send(body: FormData) {
    this.body = body;
  }

  abort() {
    this.abortCalls += 1;
    this.onabort?.();
  }

  progress(event: Partial<ProgressEvent>) {
    this.upload.onprogress?.(event as ProgressEvent);
  }

  respond(status: number, text: string, contentType = "application/json") {
    this.status = status;
    this.responseText = text;
    this.responseHeaders["Content-Type"] = contentType;
    this.onload?.();
  }
}

function sent(): FakeRequest {
  const request = FakeRequest.all.at(-1);
  if (!request) throw new Error("no request was opened");
  return request;
}

describe("uploadWithProgress, the edges", () => {
  beforeEach(() => {
    FakeRequest.all = [];
    vi.stubGlobal("XMLHttpRequest", FakeRequest);
    openSessionGate();
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    openSessionGate();
    clearActiveCompanyId();
  });

  it("sends only the file as the multipart body and lets the browser set the content type", async () => {
    const promise = uploadWithProgress("/observations/o1/attachments", new File(["abc"], "foto.jpg", { type: "image/jpeg" }));
    const request = sent();
    request.respond(201, "{}");
    await promise;

    expect([...(request.body?.keys() ?? [])]).toEqual(["file"]);
    expect(request.headers["Content-Type"]).toBeUndefined();
    expect(request.headers.Accept).toBe("application/json");
    expect(request.timeout).toBe(0);
  });

  it("uses the field it is given", async () => {
    const promise = uploadWithProgress("/x", new Blob(["x"]), { field: "certificate" });
    const request = sent();
    request.respond(201, "{}");
    await promise;

    expect(request.body?.has("certificate")).toBe(true);
    expect(request.body?.has("file")).toBe(false);
  });

  it("sends no company header when no company is active", async () => {
    clearActiveCompanyId();
    const promise = uploadWithProgress("/x", new Blob(["x"]));
    const request = sent();
    request.respond(201, "{}");
    await promise;

    expect(request.headers["X-Company-Id"]).toBeUndefined();
  });

  it("reports a 401 as the ended session, so the app can send the user to /entrar", async () => {
    const promise = uploadWithProgress("/x", new Blob(["x"]));
    sent().respond(401, JSON.stringify({ error: { code: "unauthenticated", message: "Entre de novo.", field: null } }));

    const error = await promise.catch((reason: unknown) => reason);
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 401, code: "unauthenticated" });
  });

  it("keeps the API's message for a 403 and a 404", async () => {
    const forbidden = uploadWithProgress("/x", new Blob(["x"]));
    sent().respond(
      403,
      JSON.stringify({
        error: { code: "forbidden", message: "Você não pode enviar arquivos para esta observação.", field: null },
      }),
    );
    await expect(forbidden).rejects.toMatchObject({
      status: 403,
      message: "Você não pode enviar arquivos para esta observação.",
    });

    const missing = uploadWithProgress("/x", new Blob(["x"]));
    sent().respond(404, JSON.stringify({ error: { code: "not_found", message: "Esta observação não existe mais.", field: null } }));
    await expect(missing).rejects.toMatchObject({ status: 404, message: "Esta observação não existe mais." });
  });

  it("keeps the code and field of a 422 attachment_limit", async () => {
    const promise = uploadWithProgress("/x", new Blob(["x"]));
    sent().respond(
      422,
      JSON.stringify({ error: { code: "attachment_limit", message: "Esta observação já tem 10 fotos.", field: "file" } }),
    );

    await expect(promise).rejects.toMatchObject({
      status: 422,
      code: "attachment_limit",
      field: "file",
      message: "Esta observação já tem 10 fotos.",
    });
  });

  it("does not show the page of a proxy: an HTML error becomes a generic message, not markup", async () => {
    const promise = uploadWithProgress("/x", new Blob(["x"]));
    sent().respond(502, "<html><body>Bad gateway</body></html>", "text/html");

    const error = await promise.catch((reason: unknown) => reason);
    expect(error).toBeInstanceOf(ApiError);
    expect((error as ApiError).status).toBe(502);
    expect((error as ApiError).message).not.toContain("<html");
  });

  it("answers an unreadable success body as an internal error", async () => {
    const promise = uploadWithProgress("/x", new Blob(["x"]));
    sent().respond(201, "<html>ok</html>", "text/html");

    await expect(promise).rejects.toMatchObject({ status: 500, code: "internal" });
  });

  it("resolves null for a success with no body", async () => {
    const promise = uploadWithProgress("/x", new Blob(["x"]));
    sent().respond(204, "");

    await expect(promise).resolves.toBeNull();
  });

  it("reports a timeout as the network error", async () => {
    const promise = uploadWithProgress("/x", new Blob(["x"]));
    sent().ontimeout?.();

    await expect(promise).rejects.toMatchObject({ status: 0, code: "network" });
  });

  it("falls back to the file's size when the browser cannot compute the total, and never reports more than the total", async () => {
    const onProgress = vi.fn();
    const promise = uploadWithProgress("/x", new Blob(["abcd"]), { onProgress });
    const request = sent();
    request.progress({ loaded: 2, total: 0, lengthComputable: false });
    request.progress({ loaded: 99, total: 10, lengthComputable: true });
    request.respond(201, "{}");
    await promise;

    expect(onProgress.mock.calls).toEqual([[{ loaded: 2, total: 4 }], [{ loaded: 10, total: 10 }]]);
  });

  it("does not need a progress callback", async () => {
    const promise = uploadWithProgress("/x", new Blob(["x"]));
    const request = sent();
    expect(() => request.progress({ loaded: 1, total: 1, lengthComputable: true })).not.toThrow();
    request.respond(201, "{}");
    await promise;
  });

  it("does not open a request when the signal was already aborted", async () => {
    const controller = new AbortController();
    controller.abort();

    await expect(uploadWithProgress("/x", new Blob(["x"]), { signal: controller.signal })).rejects.toMatchObject({
      name: "AbortError",
    });
    expect(FakeRequest.all).toHaveLength(0);
  });

  it("stops listening to the signal once the upload ended", async () => {
    const controller = new AbortController();
    const promise = uploadWithProgress("/x", new Blob(["x"]), { signal: controller.signal });
    const request = sent();
    request.respond(201, "{}");
    await promise;

    controller.abort();

    expect(request.abortCalls).toBe(0);
  });

  it("refuses to start when the session ended on this very page", async () => {
    closeSessionGate(window.location.pathname);

    await expect(uploadWithProgress("/x", new Blob(["x"]))).rejects.toMatchObject({
      status: 401,
      code: "unauthenticated",
    });
    expect(FakeRequest.all).toHaveLength(0);
  });

  it("reopens the gate and sends when the session ended on another page", async () => {
    closeSessionGate("/outra-pagina");

    const promise = uploadWithProgress("/x", new Blob(["x"]));
    sent().respond(201, "{}");
    await promise;

    expect(isSessionGateClosed()).toBe(false);
    expect(FakeRequest.all).toHaveLength(1);
  });
});
