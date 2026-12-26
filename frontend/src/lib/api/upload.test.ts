import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { endSharedSession, setActiveCompanyId } from "@/lib/active-company";

import { ApiError } from "./api-error";
import { uploadWithProgress } from "./upload";

type Listener = (event: ProgressEvent) => void;

class FakeRequest {
  static last: FakeRequest | null = null;
  method = "";
  url = "";
  withCredentials = false;
  headers: Record<string, string> = {};
  body: FormData | null = null;
  status = 0;
  responseText = "";
  responseHeaders: Record<string, string> = {};
  upload: { onprogress: Listener | null } = { onprogress: null };
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  ontimeout: (() => void) | null = null;
  onabort: (() => void) | null = null;
  aborted = false;

  constructor() {
    FakeRequest.last = this;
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
    this.aborted = true;
    this.onabort?.();
  }

  progress(loaded: number, total: number) {
    this.upload.onprogress?.({ loaded, total, lengthComputable: true } as ProgressEvent);
  }

  respond(status: number, body: unknown) {
    this.status = status;
    this.responseText = JSON.stringify(body);
    this.responseHeaders["Content-Type"] = "application/json";
    this.onload?.();
  }
}

function current(): FakeRequest {
  if (!FakeRequest.last) throw new Error("no request");
  return FakeRequest.last;
}

describe("uploadWithProgress", () => {
  beforeEach(() => {
    FakeRequest.last = null;
    vi.stubGlobal("XMLHttpRequest", FakeRequest);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("posts the file as multipart with the session cookie and the active company, and reports progress", async () => {
    setActiveCompanyId("company-1");
    const onProgress = vi.fn();
    const photo = new File(["abc"], "foto.jpg", { type: "image/jpeg" });

    const sent = uploadWithProgress<{ data: { id: string } }>("/observations/o1/attachments", photo, {
      onProgress,
    });
    const request = current();
    request.progress(1, 3);
    request.progress(3, 3);
    request.respond(201, { data: { id: "a1" } });

    await expect(sent).resolves.toEqual({ data: { id: "a1" } });
    expect(request.method).toBe("POST");
    expect(request.url).toBe("http://api.test/observations/o1/attachments");
    expect(request.withCredentials).toBe(true);
    expect(request.headers["X-Company-Id"]).toBe("company-1");
    expect(request.body?.get("file")).toBeInstanceOf(File);
    expect((request.body?.get("file") as File).name).toBe("foto.jpg");
    expect(onProgress.mock.calls).toEqual([[{ loaded: 1, total: 3 }], [{ loaded: 3, total: 3 }]]);
  });

  it("sends with PUT when asked", async () => {
    const sent = uploadWithProgress("/company/logo", new Blob(["x"]), { method: "PUT" });
    current().respond(200, {});

    await sent;
    expect(current().method).toBe("PUT");
  });

  it("turns the API's error body into an ApiError", async () => {
    const sent = uploadWithProgress("/observations/o1/attachments", new Blob(["x"]));
    current().respond(422, {
      error: { code: "invalid", message: "A foto passa de 10 MB.", field: "file" },
    });

    const error = await sent.catch((reason: unknown) => reason);
    expect(error).toBeInstanceOf(ApiError);
    expect(error).toMatchObject({ status: 422, code: "invalid", message: "A foto passa de 10 MB.", field: "file" });
  });

  it("keeps the message of a busy server", async () => {
    const sent = uploadWithProgress("/x", new Blob(["x"]));
    current().respond(503, {
      error: {
        code: "busy",
        message: "Muitos arquivos sendo enviados agora. Tente novamente em instantes.",
        field: null,
      },
    });

    await expect(sent).rejects.toMatchObject({ status: 503, code: "busy" });
  });

  it("reports a dropped connection as the network error", async () => {
    const sent = uploadWithProgress("/x", new Blob(["x"]));
    current().onerror?.();

    await expect(sent).rejects.toMatchObject({
      status: 0,
      code: "network",
      message: "Sem conexão com o servidor. Confira a internet e tente de novo.",
    });
  });

  it("says the upload was cut on a route that is not released yet", async () => {
    const sent = uploadWithProgress("/contracts/c1/attachments", new Blob(["x"]), {
      staged: { purpose: "finance_contract_attachment", target: { contract_id: "c1" } },
    });
    current().onerror?.();

    await expect(sent).rejects.toMatchObject({
      status: 0,
      code: "network",
      message: "O envio foi interrompido. Verifique a conexão e envie o arquivo de novo.",
    });
  });

  it("stops when the signal aborts", async () => {
    const controller = new AbortController();
    const sent = uploadWithProgress("/x", new Blob(["x"]), { signal: controller.signal });
    controller.abort();

    await expect(sent).rejects.toMatchObject({ name: "AbortError" });
    expect(current().aborted).toBe(true);
  });

  it.each([
    ["is stored", (request: FakeRequest) => request.respond(201, {})],
    ["is refused", (request: FakeRequest) => request.respond(422, {})],
    ["gets no answer", (request: FakeRequest) => request.onerror?.()],
    ["takes too long", (request: FakeRequest) => request.ontimeout?.()],
  ])("tells nothing after Sair when it %s", async (_name, answer) => {
    const told = vi.fn();
    void uploadWithProgress("/x", new Blob(["x"])).then(told, told);
    const request = current();

    endSharedSession();
    answer(request);
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(told).not.toHaveBeenCalled();
  });

  it("never sends the device's file name", async () => {
    const sent = uploadWithProgress("/x", new File(["v"], "IMG_4821.MOV", { type: "video/quicktime" }));
    const request = current();
    request.respond(201, {});

    await sent;
    expect((request.body?.get("file") as File).name).toBe("video.mov");
  });

  it("uses the company it is given over the stored one", async () => {
    setActiveCompanyId("company-1");
    const sent = uploadWithProgress("/x", new Blob(["x"]), { companyId: "company-2" });
    const request = current();
    request.respond(204, "");

    await sent;
    expect(request.headers["X-Company-Id"]).toBe("company-2");
  });
});
