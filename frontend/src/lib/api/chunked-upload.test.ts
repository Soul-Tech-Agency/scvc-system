import { HttpResponse, http as rawHttp } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { parseMultipart, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import {
  OPENED_EXPIRES_AT,
  PART_SIZE,
  STAGED_EXPIRES_AT,
  digestOf,
  serveUploads,
  type Failure,
  type UploadServer,
} from "@/test/msw/uploads";
import { gate } from "@/test/uploads";

import {
  PART_TIMEOUT_MS,
  cancelUpload,
  fetchLiveUploads,
  isUploadError,
  percentOf,
  uploadInParts,
  type UploadError,
  type UploadSnapshot,
} from "./chunked-upload";
import { uploadWithProgress } from "./upload";
import type { StagedTarget } from "./upload-paths";

const released = vi.hoisted(() => ({ on: true }));
vi.mock("@/lib/api/upload-release", () => ({ isReleased: () => released.on }));

const COMPANY = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10";
const CONTRACT = "0c000000-0000-4000-8000-000000000009";
const staged: StagedTarget = { purpose: "finance_contract_attachment", target: { contract_id: CONTRACT } };

function bytesOfSize(size: number): Uint8Array<ArrayBuffer> {
  const bytes = new Uint8Array(size);
  for (let index = 0; index < size; index += 1) bytes[index] = (index * 31 + (index >> 12)) & 0xff;
  return bytes;
}

function pdf(size: number, name = "contrato-004-assinado.pdf"): File {
  return new File([bytesOfSize(size)], name, { type: "application/pdf" });
}

const network: Failure = "network";
const busy: Failure = { status: 503, code: "busy", message: "Muitos arquivos sendo enviados agora. Tente novamente em instantes." };

function setOnline(online: boolean) {
  vi.spyOn(navigator, "onLine", "get").mockReturnValue(online);
}

async function failureOf(sent: Promise<unknown>): Promise<UploadError> {
  const error = await sent.then(
    () => null,
    (reason: unknown) => reason,
  );
  if (!isUploadError(error)) throw new Error(`expected an upload error, got ${String(error)}`);
  return error;
}

let api: UploadServer;
let clock: ReturnType<typeof setInterval> | undefined;

function holdClock() {
  clearInterval(clock);
}

async function until(check: () => void) {
  const limit = performance.now() + 5_000;
  for (;;) {
    try {
      check();
      return;
    } catch (error) {
      if (performance.now() > limit) throw error;
      await new Promise((resolve) => setImmediate(resolve));
    }
  }
}

beforeEach(() => {
  released.on = true;
  setActiveCompanyId(COMPANY);
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  clock = setInterval(() => vi.advanceTimersByTime(250), 5);
  api = serveUploads();
});

afterEach(() => {
  holdClock();
  vi.useRealTimers();
});

describe("uploadInParts", () => {
  it("opens with the size and the SHA-256, and stores the same bytes in 1 MiB parts", async () => {
    const file = pdf(3 * PART_SIZE + 512);
    const id = await uploadInParts(file, staged, { companyId: COMPANY });

    const content = Buffer.from(await file.arrayBuffer());
    expect(api.opens).toEqual([
      { input: { ...staged, size_bytes: file.size, sha256: digestOf(content) }, company: COMPANY },
    ]);
    expect(api.bytesOf(id).equals(content)).toBe(true);
    expect(api.sessions.get(id)?.state).toBe("complete");
    expect(api.partCalls.every((call) => call.company === COMPANY)).toBe(true);
  });

  it("sends part 1 alone and then at most two parts at a time", async () => {
    const seen: number[] = [];
    let duringFirst = 0;
    const second = gate();
    const third = gate();
    api.onPart = async ({ n }) => {
      seen.push(n);
      if (n === 2) second.open();
      if (n === 3) third.open();
      if (n === 2) await third.wait;
      if (n === 3) await second.wait;
      await new Promise((resolve) => setTimeout(resolve, 20));
      if (n === 1) duringFirst = seen.length;
    };
    await uploadInParts(pdf(5 * PART_SIZE), staged);

    expect(seen[0]).toBe(1);
    expect(duringFirst).toBe(1);
    expect(api.peak).toBe(2);
    expect([...seen].sort()).toEqual([1, 2, 3, 4, 5]);
  });

  it("sends a small file as one part", async () => {
    const id = await uploadInParts(pdf(900), staged);
    expect(api.partCalls).toEqual([{ id, n: 1, company: COMPANY }]);
  });

  it("shows no progress and no deadline before part 1 passed, and never goes back", async () => {
    const seen: UploadSnapshot[] = [];
    await uploadInParts(pdf(4 * PART_SIZE), staged, { onUpload: (snapshot) => seen.push(snapshot) });

    expect(seen[0]).toMatchObject({ status: "checking", receivedBytes: 0, expiresAt: null });
    expect(seen.filter((each) => each.partsReceived === 0).every((each) => each.expiresAt === null)).toBe(true);
    expect(seen.some((each) => each.expiresAt === OPENED_EXPIRES_AT)).toBe(false);
    const sent = seen.filter((each) => each.partsReceived > 0);
    expect(sent[0].expiresAt).toBe(STAGED_EXPIRES_AT);
    const percents = sent.map(percentOf);
    expect(percents).toEqual([...percents].sort((a, b) => a - b));
    expect(percents.at(-1)).toBe(100);
  });

  it("resumes with only the missing parts and says from where", async () => {
    const file = pdf(5 * PART_SIZE);
    api.failPart = ({ n }) => (n > 3 ? network : null);
    const interrupted = await failureOf(uploadInParts(file, staged));
    expect(interrupted.outcome).toBe("interrupted");

    api.failPart = () => null;
    api.partCalls.length = 0;
    const seen: UploadSnapshot[] = [];
    const again = pdf(5 * PART_SIZE, "outro-nome.pdf");
    const id = await uploadInParts(again, staged, { onUpload: (snapshot) => seen.push(snapshot) });

    expect(id).toBe(interrupted.snapshot.uploadId);
    expect(api.partCalls.map((call) => call.n).sort()).toEqual([4, 5]);
    expect(seen.find((each) => each.resumedFrom !== null)?.resumedFrom).toBe(60);
    expect(api.bytesOf(id).equals(Buffer.from(await file.arrayBuffer()))).toBe(true);
  });

  it("does not call an opened upload without parts a resume", async () => {
    api.failPart = () => network;
    await failureOf(uploadInParts(pdf(2 * PART_SIZE), staged));
    api.failPart = () => null;
    const seen: UploadSnapshot[] = [];
    await uploadInParts(pdf(2 * PART_SIZE), staged, { onUpload: (snapshot) => seen.push(snapshot) });
    expect(seen.every((each) => each.resumedFrom === null)).toBe(true);
  });

  it("sends nothing again when the upload is already complete", async () => {
    const id = await uploadInParts(pdf(2 * PART_SIZE), staged);
    api.partCalls.length = 0;
    expect(await uploadInParts(pdf(2 * PART_SIZE), staged)).toBe(id);
    expect(api.partCalls).toEqual([]);
  });

  it("opens another upload for other content or another record", async () => {
    const first = await uploadInParts(pdf(100), staged);
    const second = await uploadInParts(pdf(101), staged);
    const third = await uploadInParts(pdf(100), { purpose: "finance_contract_attachment", target: { contract_id: "other" } });
    expect(new Set([first, second, third]).size).toBe(3);
  });

  it("retries a part after 1 s, 3 s and 9 s and then stops as interrupted, keeping what was stored", async () => {
    holdClock();
    api.failPart = ({ n }) => (n === 2 ? busy : null);
    const seen: UploadSnapshot[] = [];
    const sent = failureOf(uploadInParts(pdf(2 * PART_SIZE), staged, { onUpload: (snapshot) => seen.push(snapshot) }));
    const tries = () => api.partCalls.filter((call) => call.n === 2).length;

    for (const [index, delay] of [1_000, 3_000, 9_000].entries()) {
      await until(() => expect(seen.at(-1)?.retry).toEqual({ attempt: index + 1, of: 3 }));
      expect(tries()).toBe(index + 1);
      await vi.advanceTimersByTimeAsync(delay - 1);
      expect(tries()).toBe(index + 1);
      await vi.advanceTimersByTimeAsync(1);
      await until(() => expect(tries()).toBe(index + 2));
    }

    const error = await sent;
    expect(error).toMatchObject({ outcome: "interrupted", code: "busy", message: "Envio interrompido em 50%." });
    expect(error.snapshot).toMatchObject({ partsReceived: 1, expiresAt: STAGED_EXPIRES_AT });
  });

  it("retries a part whose digest did not match on arrival", async () => {
    let refused = 0;
    api.failPart = ({ n }) => {
      if (n !== 2 || refused > 0) return null;
      refused += 1;
      return { status: 422, code: "invalid", message: "Parte inválida.", field: "part" };
    };
    await uploadInParts(pdf(2 * PART_SIZE), staged);
    expect(api.partCalls.map((call) => call.n)).toEqual([1, 2, 2]);
  });

  it("retries part 1 too when it was only damaged on the way", async () => {
    let refused = 0;
    api.failPart = () => {
      refused += 1;
      return refused === 1 ? { status: 422, code: "invalid", message: "Parte inválida.", field: "part" } : null;
    };
    await uploadInParts(pdf(2 * PART_SIZE), staged);
    expect(api.partCalls.map((call) => call.n)).toEqual([1, 1, 2]);
  });

  it("stops at once when part 1 is refused, with the API's text and no other part", async () => {
    const message = "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP).";
    api.failPart = ({ n }) => (n === 1 ? { status: 422, code: "invalid", message, field: "file" } : null);
    const error = await failureOf(uploadInParts(pdf(3 * PART_SIZE), staged));
    expect(error).toMatchObject({ outcome: "refused", message });
    expect(api.partCalls).toHaveLength(1);
  });

  it("stops as interrupted at once when a part is refused as too large", async () => {
    api.failPart = ({ n }) => (n > 1 ? { status: 413, code: "payload_too_large", message: "O arquivo passa de 20 MB." } : null);
    await expect(uploadInParts(pdf(2 * PART_SIZE), staged)).rejects.toMatchObject({
      outcome: "interrupted",
      message: "Envio interrompido em 50%.",
    });
    expect(api.partCalls).toHaveLength(2);
  });

  it("refuses a size over the limit at the open, before any part", async () => {
    api.failOpen = [{ status: 422, code: "invalid", message: "O arquivo passa de 20 MB.", field: "size_bytes" }];
    const error = await failureOf(uploadInParts(pdf(100), staged));
    expect(error).toMatchObject({ outcome: "refused", message: "O arquivo passa de 20 MB." });
    expect(api.partCalls).toEqual([]);
  });

  it("passes the record's own refusal at the open through, as the route answers today", async () => {
    api.failOpen = [{ status: 422, code: "attachment_limit", message: "Este contrato já tem 10 arquivos." }];
    const error: unknown = await uploadInParts(pdf(100), staged).catch((reason: unknown) => reason);
    expect(isUploadError(error)).toBe(false);
    expect(error).toMatchObject({ status: 422, code: "attachment_limit" });
  });

  it.each([
    ["upload_budget", "Você já tem 100 MB de arquivos sendo enviados. Termine ou cancele um envio e tente de novo."],
    ["too_many_requests", "Muitas tentativas. Tente novamente mais tarde."],
  ])("does not insist on a 429 %s", async (code, message) => {
    api.failOpen = [{ status: 429, code, message }];
    const error = await failureOf(uploadInParts(pdf(100), staged));
    expect(error).toMatchObject({ outcome: "retry", code, message });
    expect(api.opens).toHaveLength(1);
  });

  it.each([
    [410, "upload_expired", "O envio expirou. Envie o arquivo de novo."],
    [404, "not_found", "Este envio não existe mais. Envie o arquivo de novo."],
    [409, "conflict", "Não foi possível continuar este envio. Envie o arquivo de novo."],
    [409, "part_order", "Não foi possível continuar este envio. Envie o arquivo de novo."],
  ] as const)("asks to send again from zero on %s %s", async (status, code, message) => {
    api.failPart = ({ n }) => (n === 2 ? { status, code, message: "texto da API" } : null);
    const error = await failureOf(uploadInParts(pdf(2 * PART_SIZE), staged));
    expect(error).toMatchObject({ outcome: "restart", message });
  });

  it("drops the upload in conflict so that the next one starts from zero", async () => {
    api.failPart = ({ n }) => (n === 2 ? { status: 409, code: "conflict", message: "x" } : null);
    const error = await failureOf(uploadInParts(pdf(2 * PART_SIZE), staged));
    expect(api.canceled).toEqual([error.snapshot.uploadId]);
    api.failPart = () => null;
    expect(await uploadInParts(pdf(2 * PART_SIZE), staged)).not.toBe(error.snapshot.uploadId);
  });

  it("waits without a counter while offline and continues when the connection is back", async () => {
    holdClock();
    setOnline(false);
    api.failPart = ({ n }) => (n === 2 ? network : null);
    const seen: UploadSnapshot[] = [];
    const sent = uploadInParts(pdf(2 * PART_SIZE), staged, { onUpload: (snapshot) => seen.push(snapshot) });
    await until(() => expect(seen.at(-1)).toMatchObject({ status: "offline", retry: null }));
    await vi.advanceTimersByTimeAsync(60_000);
    expect(api.partCalls).toHaveLength(2);

    setOnline(true);
    api.failPart = () => null;
    window.dispatchEvent(new Event("online"));
    await sent;
    expect(api.partCalls).toHaveLength(3);
  });

  it("tries at once when the page is visible again", async () => {
    holdClock();
    let fail = true;
    api.failPart = ({ n }) => (n === 2 && fail ? network : null);
    const seen: UploadSnapshot[] = [];
    const sent = uploadInParts(pdf(2 * PART_SIZE), staged, { onUpload: (snapshot) => seen.push(snapshot) });
    await until(() => expect(seen.at(-1)?.status).toBe("retrying"));
    fail = false;
    document.dispatchEvent(new Event("visibilitychange"));
    await sent;
  });

  it("gives up on a part that hangs and sends it again", async () => {
    holdClock();
    let hung = false;
    api.onPart = ({ n }) => {
      if (n !== 1 || hung) return;
      hung = true;
      return new Promise<void>(() => undefined);
    };
    const seen: UploadSnapshot[] = [];
    const sent = uploadInParts(pdf(10), staged, { onUpload: (snapshot) => seen.push(snapshot) });
    await until(() => expect(hung).toBe(true));
    await vi.advanceTimersByTimeAsync(PART_TIMEOUT_MS);
    await until(() => expect(seen.at(-1)?.status).toBe("retrying"));
    await vi.advanceTimersByTimeAsync(1_000);
    await sent;
  });

  it("stops on abort without another request", async () => {
    const controller = new AbortController();
    api.onPart = ({ n }) => {
      if (n === 2) controller.abort();
    };
    await expect(uploadInParts(pdf(6 * PART_SIZE), staged, { signal: controller.signal })).rejects.toMatchObject({
      name: "AbortError",
    });
    const calls = api.partCalls.length;
    await vi.advanceTimersByTimeAsync(20_000);
    expect(api.partCalls).toHaveLength(calls);
  });

  it("cancels on the server and tries the cancel once more when it fails", async () => {
    let calls = 0;
    server.use(
      rawHttp.delete(`${API_URL}/uploads/:id`, () => {
        calls += 1;
        return calls === 1 ? HttpResponse.error() : new HttpResponse(null, { status: 204 });
      }),
    );
    await cancelUpload("u1");
    expect(calls).toBe(2);
  });

  it("reads the member's own uploads of the company it is asked for", async () => {
    const companies: (string | null)[] = [];
    const mine = { data: [], meta: { held_bytes: 0, held_elsewhere_bytes: 5, limit_bytes: 100 } };
    server.use(
      rawHttp.get(`${API_URL}/uploads`, ({ request }) => {
        companies.push(request.headers.get("X-Company-Id"));
        return HttpResponse.json(mine);
      }),
    );
    expect(await fetchLiveUploads("other")).toEqual(mine);
    expect(companies).toEqual(["other"]);
  });
});

describe("uploadWithProgress on a route enabled for parts", () => {
  let posted: { form: ParsedForm; company: string | null; key: string | null }[];
  let replies: (() => Response)[];

  beforeEach(() => {
    posted = [];
    replies = [];
    vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
    server.use(
      rawHttp.post(`${API_URL}/contracts/:id/attachments`, async ({ request }) => {
        posted.push({
          form: parseMultipart(await request.text(), request.headers.get("Content-Type") ?? ""),
          company: request.headers.get("X-Company-Id"),
          key: request.headers.get("Idempotency-Key"),
        });
        return (replies.shift() ?? (() => HttpResponse.json({ data: { id: "a1" } }, { status: 201 })))();
      }),
    );
  });

  const send = (options: Parameters<typeof uploadWithProgress>[2] = {}) =>
    uploadWithProgress<{ data: { id: string } }>(`/contracts/${CONTRACT}/attachments`, pdf(PART_SIZE + 1), {
      staged,
      companyId: COMPANY,
      fileName: "contrato.pdf",
      parts: [["type", "contrato"]],
      headers: { "Idempotency-Key": "k1" },
      ...options,
    });

  const refusal = (status: number, code: string, message: string, field: string | null = null) => () =>
    HttpResponse.json({ error: { code, message, field } }, { status });

  it("names the finished upload and the file in the route's usual request, without the file", async () => {
    await expect(send()).resolves.toEqual({ data: { id: "a1" } });
    const [request] = posted;
    expect(request.form.get("upload_id")).toBe([...api.sessions.keys()][0]);
    expect(request.form.get("file_name")).toBe("contrato.pdf");
    expect(request.form.get("type")).toBe("contrato");
    expect(request.form.has("file")).toBe(false);
    expect(request).toMatchObject({ company: COMPANY, key: "k1" });
  });

  it("keeps the single request while the route is not enabled", async () => {
    released.on = false;
    await send();
    expect(api.opens).toEqual([]);
    expect(posted[0].form.has("file")).toBe(true);
    expect(posted[0].form.has("upload_id")).toBe(false);
  });

  it("keeps the company of the start when the active one changes meanwhile", async () => {
    api.onPart = ({ n }) => {
      if (n === 1) setActiveCompanyId("another");
    };
    await send({ companyId: undefined });
    expect(api.partCalls.every((call) => call.company === COMPANY)).toBe(true);
    expect(posted[0].company).toBe(COMPANY);
  });

  it("says attaching during the final call", async () => {
    const seen: UploadSnapshot[] = [];
    await send({ onUpload: (snapshot) => seen.push(snapshot) });
    expect(seen.at(-1)?.status).toBe("attaching");
  });

  it("repeats a busy final call every 5 s, three times, without sending parts again", async () => {
    replies = Array.from({ length: 4 }, () => refusal(503, "busy", "x"));
    const error = await failureOf(send());
    expect(error).toMatchObject({ outcome: "retry", message: "Muitos arquivos sendo enviados agora. Tente novamente em instantes." });
    expect(posted).toHaveLength(4);
    expect(api.partCalls).toHaveLength(2);
  });

  it("offers to send again when the final call is refused for too many tries, without repeating it", async () => {
    const message = "Muitas tentativas. Tente novamente mais tarde.";
    replies = [refusal(429, "too_many_requests", message)];
    expect(await failureOf(send())).toMatchObject({ outcome: "retry", message });
    expect(posted).toHaveLength(1);
  });

  it("waits while another tab attaches the same upload", async () => {
    replies = [refusal(409, "upload_in_use", "x")];
    const seen: UploadSnapshot[] = [];
    await send({ onUpload: (snapshot) => seen.push(snapshot) });
    expect(seen.at(-1)).toMatchObject({ status: "attaching", inUse: true });
    expect(posted).toHaveLength(2);
  });

  it("opens again once when the API says parts are missing", async () => {
    replies = [refusal(409, "upload_incomplete", "x")];
    await send();
    expect(api.opens).toHaveLength(2);
    expect(posted).toHaveLength(2);
  });

  it("stops as interrupted when the API says so twice", async () => {
    replies = [refusal(409, "upload_incomplete", "x"), refusal(409, "upload_incomplete", "x")];
    expect(await failureOf(send())).toMatchObject({ outcome: "interrupted" });
  });

  it.each([
    [422, "upload_corrupt", null, "restart", "Não foi possível conferir o arquivo. Envie de novo."],
    [410, "upload_expired", "upload_id", "restart", "O envio expirou. Envie o arquivo de novo."],
    [404, "not_found", "upload_id", "restart", "Este envio não existe mais. Envie o arquivo de novo."],
    [422, "invalid", "upload_id", "refused", "Este envio é de outro arquivo ou registro. Escolha o arquivo de novo."],
  ] as const)("turns %s %s of the final call into the screen's text", async (status, code, field, outcome, message) => {
    replies = [refusal(status, code, "texto da API", field)];
    expect(await failureOf(send())).toMatchObject({ outcome, message });
  });

  it("passes the record's own refusal of the final call through", async () => {
    replies = [refusal(409, "possible_duplicate", "Possível duplicidade.")];
    const error: unknown = await send().catch((reason: unknown) => reason);
    expect(isUploadError(error)).toBe(false);
    expect(error).toMatchObject({ status: 409, code: "possible_duplicate" });
  });
});
