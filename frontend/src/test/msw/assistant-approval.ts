import { HttpResponse, http } from "msw";

import { API_URL } from "./http";
import { server } from "./server";

import type { Approval } from "@/features/assistant-approval/api/approval";

export const APPROVAL_ID = "01960000-0000-7000-8000-00000000bb01";

export function anApproval(overrides: Partial<Approval> = {}): Approval {
  return {
    id: APPROVAL_ID,
    company_name: "Cerealista Boa Safra",
    client_name: "Claude",
    created_at: "2099-11-04T12:00:00Z",
    expires_at: "2099-11-04T12:10:00Z",
    state: "awaiting",
    summary: [
      [
        "Emitir nota fiscal da venda 123, para Maria Silva (CPF 123.456.789-09)",
        "Ambiente: produção",
        "Total: R$ 1.250,00",
      ],
    ],
    ...overrides,
  };
}

export function anApprovalError(code: string, message: string) {
  return { error: { code, message, field: null } };
}

export type ApprovalServer = { approvals: string[]; refusals: string[]; reads: number };

type Options = {
  approval?: Approval;
  readStatus?: number;
  approveStatus?: number;
  refuseStatus?: number;
  afterDecision?: Approval["state"];
};

export function serveApproval({
  approval = anApproval(),
  readStatus = 200,
  approveStatus = 200,
  refuseStatus = 200,
  afterDecision,
}: Options = {}): ApprovalServer {
  const state: ApprovalServer = { approvals: [], refusals: [], reads: 0 };
  let current = approval;
  const failure = (status: number) =>
    status === 404
      ? HttpResponse.json(anApprovalError("not_found", "Registro não encontrado."), { status })
      : status === 409
        ? HttpResponse.json(
            anApprovalError(NOT_AWAITING, "Esta confirmação não espera mais aprovação."),
            { status },
          )
        : HttpResponse.json(anApprovalError("internal", "Erro interno. Tente novamente."), { status });
  server.use(
    http.get(`${API_URL}/assistant/confirmations/:id`, () => {
      state.reads += 1;
      return readStatus === 200 ? HttpResponse.json({ data: current }) : failure(readStatus);
    }),
    http.post(`${API_URL}/assistant/confirmations/:id/approve`, ({ params }) => {
      state.approvals.push(String(params.id));
      if (approveStatus !== 200) {
        if (afterDecision) current = { ...current, state: afterDecision };
        return failure(approveStatus);
      }
      current = { ...current, state: "approved" };
      return HttpResponse.json({ data: { id: current.id, state: current.state } });
    }),
    http.post(`${API_URL}/assistant/confirmations/:id/refuse`, ({ params }) => {
      state.refusals.push(String(params.id));
      if (refuseStatus !== 200) {
        if (afterDecision) current = { ...current, state: afterDecision };
        return failure(refuseStatus);
      }
      current = { ...current, state: "refused" };
      return HttpResponse.json({ data: { id: current.id, state: current.state } });
    }),
  );
  return state;
}

const NOT_AWAITING = "confirmation_not_awaiting";
