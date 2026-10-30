import { HttpResponse, http as raw } from "msw";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { ContractAttachment } from "../api/contract-attachments-contract";
import type { Contract } from "../api/contracts";
import { CONTRACT_ID, aContract } from "./factories";

export const USER_ANA = "01960000-0000-7000-8000-0000000000b1";
export const USER_BETO = "01960000-0000-7000-8000-0000000000b2";

export function anAttachment(overrides: Partial<ContractAttachment> = {}): ContractAttachment {
  return {
    id: "01960000-0000-7000-8000-0000000003a1",
    kind: "document",
    content_type: "application/pdf",
    size_bytes: 3_355_443,
    file_name: "contrato-004-2026-1.pdf",
    uploaded_by: { user_id: USER_ANA, name: "Ana", member: true },
    uploaded_at: "2026-10-30T17:05:00Z",
    removed_by: null,
    removed_at: null,
    ...overrides,
  };
}

export function withCopies(attachments: ContractAttachment[], overrides: Partial<Contract> = {}): Contract {
  return {
    ...aContract(overrides),
    signed: attachments.some((each) => each.removed_at === null),
    attachments,
  } as Contract;
}

export type AttachmentCalls = { uploads: number; removed: string[] };

function cors(request: Request): Record<string, string> {
  return {
    "Access-Control-Allow-Origin": request.headers.get("Origin") ?? "*",
    "Access-Control-Allow-Credentials": "true",
    "Access-Control-Allow-Headers": "x-company-id, accept, content-type",
    "Access-Control-Allow-Methods": "POST, GET, DELETE, OPTIONS",
  };
}

async function withCors(request: Request, response: Response | Promise<Response>): Promise<Response> {
  const settled = await response;
  const headers = new Headers(settled.headers);
  for (const [name, value] of Object.entries(cors(request))) headers.set(name, value);
  return new Response(settled.body, { status: settled.status, headers });
}

export function serveAttachmentRoutes(
  respond: (call: number) => Response | Promise<Response> = () =>
    HttpResponse.json({ data: anAttachment({ id: "new" }) }, { status: 201 }),
): AttachmentCalls {
  const calls: AttachmentCalls = { uploads: 0, removed: [] };
  server.use(
    raw.options(`${API_URL}/contracts/${CONTRACT_ID}/attachments`, ({ request }) => {
      return new Response(null, { status: 204, headers: cors(request) });
    }),
    raw.post(`${API_URL}/contracts/${CONTRACT_ID}/attachments`, ({ request }) => {
      calls.uploads += 1;
      return withCors(request, respond(calls.uploads));
    }),
    raw.delete(`${API_URL}/contracts/${CONTRACT_ID}/attachments/:id`, ({ params }) => {
      calls.removed.push(String(params.id));
      return new HttpResponse(null, { status: 204 });
    }),
    raw.get(`${API_URL}/contracts/${CONTRACT_ID}/attachments/:id`, () => {
      return new HttpResponse("%PDF-1.4", {
        headers: {
          "Content-Type": "application/pdf",
          "Content-Disposition": 'attachment; filename="contrato-004-2026-1.pdf"',
        },
      });
    }),
    raw.get(`${API_URL}/contracts/${CONTRACT_ID}/attachments/:id/preview`, () => {
      return new HttpResponse("jpg", { headers: { "Content-Type": "image/jpeg" } });
    }),
  );
  return calls;
}

export function apiFailure(status: number, code: string, message: string): Response {
  return HttpResponse.json({ error: { code, message, field: null } }, { status });
}
