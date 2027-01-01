import { createHash } from "node:crypto";

import { createOpenApiHttp } from "openapi-msw";

import type { LiveUploads, UploadOpenInput, UploadPaths, UploadSession } from "@/lib/api/upload-paths";

import { API_URL } from "./http";
import { server } from "./server";

export const uploadsHttp = createOpenApiHttp<UploadPaths>({ baseUrl: API_URL });

export const PART_SIZE = 1_048_576;
export const OPENED_EXPIRES_AT = "2026-11-26T15:00:00Z";
export const STAGED_EXPIRES_AT = "2026-11-27T17:30:00Z";

export type Failure = { status: 403 | 404 | 409 | 410 | 413 | 422 | 429 | 500 | 503; code: string; message: string; field?: string } | "network";

export type LiveUpload = LiveUploads["data"][number];

type StoredSession = UploadSession & { sha256: string; target: string; company: string; parts: Map<number, Buffer> };

export type PartCall = { id: string; n: number; company: string | null };

export type UploadServer = {
  sessions: Map<string, StoredSession>;
  opens: { input: UploadOpenInput; company: string | null }[];
  partCalls: PartCall[];
  canceled: string[];
  canceledBy: (string | null)[];
  left: LiveUpload[];
  peak: number;
  failOpen: Failure[];
  onOpen: (count: number) => Failure | null;
  failPart: (call: PartCall) => Failure | null;
  onPart: (call: PartCall) => Promise<void> | void;
  bytesOf: (id: string) => Buffer;
};

export function digestOf(bytes: Uint8Array): string {
  return createHash("sha256").update(bytes).digest("hex");
}

export function aLiveUpload(overrides: Partial<LiveUpload> = {}): LiveUpload {
  return {
    id: "left-1",
    purpose: "tasks_observation_attachment",
    size_bytes: 60 * PART_SIZE,
    received_bytes: PART_SIZE,
    state: "open",
    last_activity_at: "2026-11-26T14:00:00Z",
    expires_at: STAGED_EXPIRES_AT,
    ...overrides,
  };
}

function errorOf(failure: Exclude<Failure, "network">) {
  return { error: { code: failure.code, message: failure.message, field: failure.field ?? null } };
}

function view(session: StoredSession): UploadSession {
  const { id, purpose, size_bytes, part_size, parts_total, received, state, expires_at } = session;
  return { id, purpose, size_bytes, part_size, parts_total, received: [...received], state, expires_at };
}

export function serveUploads(): UploadServer {
  const state: UploadServer = {
    sessions: new Map(),
    opens: [],
    partCalls: [],
    canceled: [],
    canceledBy: [],
    left: [],
    peak: 0,
    failOpen: [],
    onOpen: () => null,
    failPart: () => null,
    onPart: () => undefined,
    bytesOf: (id) => {
      const session = state.sessions.get(id);
      if (!session) throw new Error(`no session ${id}`);
      return Buffer.concat([...session.parts.entries()].sort(([a], [b]) => a - b).map(([, bytes]) => bytes));
    },
  };
  let running = 0;
  const live = new Set(["open", "complete", "claimed"]);

  server.use(
    uploadsHttp.post("/uploads", async ({ request, response }) => {
      const input = await request.json();
      const company = request.headers.get("X-Company-Id");
      state.opens.push({ input, company });
      const failure = state.failOpen.shift() ?? state.onOpen(state.opens.length);
      if (failure === "network") return response.untyped(Response.error());
      if (failure) return response.untyped(Response.json(errorOf(failure), { status: failure.status }));
      const target = JSON.stringify([input.purpose, input.target]);
      const known = [...state.sessions.values()].find(
        (each) =>
          live.has(each.state) && each.sha256 === input.sha256 && each.target === target && each.company === company,
      );
      if (known) return response(200).json({ data: view(known) });
      const session: StoredSession = {
        id: `0c000000-0000-4000-8000-${String(state.sessions.size + 1).padStart(12, "0")}`,
        purpose: input.purpose,
        size_bytes: input.size_bytes,
        part_size: PART_SIZE,
        parts_total: Math.ceil(input.size_bytes / PART_SIZE),
        received: [],
        state: "open",
        expires_at: OPENED_EXPIRES_AT,
        sha256: input.sha256,
        target,
        company: company ?? "",
        parts: new Map(),
      };
      state.sessions.set(session.id, session);
      return response(201).json({ data: view(session) });
    }),
    uploadsHttp.get("/uploads", ({ response }) => {
      const opened = [...state.sessions.values()].filter((session) => live.has(session.state));
      const data = [
        ...opened.map(({ id, purpose, size_bytes, state: step }) => aLiveUpload({ id, purpose, size_bytes, state: step })),
        ...state.left,
      ];
      const held_bytes = data.reduce((sum, { size_bytes }) => sum + size_bytes, 0);
      const meta = { held_bytes, held_elsewhere_bytes: 0, limit_bytes: 100 * PART_SIZE };
      return response(200).json({ data, meta });
    }),
    uploadsHttp.get("/uploads/{id}", ({ params, response }) => {
      const session = state.sessions.get(params.id);
      if (!session) {
        return response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } });
      }
      return response(200).json({ data: view(session) });
    }),
    uploadsHttp.delete("/uploads/{id}", ({ params, request, response }) => {
      state.canceledBy.push(request.headers.get("X-Company-Id"));
      state.canceled.push(params.id);
      const session = state.sessions.get(params.id);
      if (session) session.state = "canceled";
      state.left = state.left.filter(({ id }) => id !== params.id);
      return response(204).empty();
    }),
    uploadsHttp.put("/uploads/{id}/parts/{n}", async ({ params, request, response }) => {
      const reply = (failure: Exclude<Failure, "network">) =>
        response.untyped(Response.json(errorOf(failure), { status: failure.status }));
      const bytes = Buffer.from(await request.arrayBuffer());
      const n = Number(params.n);
      const call = { id: params.id, n, company: request.headers.get("X-Company-Id") };
      state.partCalls.push(call);
      running += 1;
      state.peak = Math.max(state.peak, running);
      try {
        await state.onPart(call);
        const failure = state.failPart(call);
        if (failure === "network") return response.untyped(Response.error());
        const session = state.sessions.get(call.id);
        if (failure) {
          if (session && failure.status === 422 && failure.field === "file") session.state = "failed";
          return reply(failure);
        }
        if (!session || session.company !== call.company) {
          return reply({ status: 404, code: "not_found", message: "Registro não encontrado." });
        }
        if (!live.has(session.state)) {
          return reply({ status: 410, code: "upload_expired", message: "O envio expirou. Selecione o arquivo de novo." });
        }
        const expected = Math.min(PART_SIZE, session.size_bytes - (n - 1) * PART_SIZE);
        if (n < 1 || n > session.parts_total || bytes.length !== expected) {
          return reply({ status: 422, code: "invalid", message: "Parte inválida.", field: "part" });
        }
        if (n !== 1 && !session.parts.has(1)) {
          return reply({ status: 409, code: "part_order", message: "Não foi possível enviar o arquivo. Selecione o arquivo de novo." });
        }
        if (request.headers.get("Part-Sha256") !== digestOf(bytes)) {
          return reply({ status: 422, code: "invalid", message: "Parte inválida.", field: "part" });
        }
        session.parts.set(n, bytes);
        session.received = [...session.parts.keys()].sort((a, b) => a - b);
        session.expires_at = STAGED_EXPIRES_AT;
        if (session.received.length === session.parts_total) session.state = "complete";
        return response(200).json({
          data: {
            received: [...session.received],
            state: session.state === "complete" ? "complete" : "open",
            expires_at: session.expires_at,
          },
        });
      } finally {
        running -= 1;
      }
    }),
  );
  return state;
}
