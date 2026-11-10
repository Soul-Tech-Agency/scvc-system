import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type {
  UpdateSettlementBody,
  UpdateTransactionBody,
  VersionedTransaction,
} from "../api/correction-contract";
import type { Settlement } from "../api/settlements";

export type Failure = { status: 400 | 403 | 404 | 409 | 422 | 500; code: string; message: string; field?: string };
/** A read has no conflict or validation outcome in the contract. */
export type ReadFailure = { status: 400 | 403 | 404 | 500; code: string; message: string };

export const CONTRACT_MESSAGES = {
  conflict: "O registro foi alterado por outra pessoa. Atualize e tente de novo.",
  forbidden: "Você não tem permissão para esta ação.",
  notFound: "Registro não encontrado.",
  offset: "Esta baixa é uma compensação da troca e não pode ser editada. Estorne a compensação para refazê-la.",
  exceeds: "O valor passa do que falta pagar desta parcela.",
  fromSettlement: "Este lançamento é de uma baixa: corrija a baixa.",
  sameAccount: "Escolha uma conta de destino diferente da de origem.",
  direction: "Não é possível trocar entrada por saída. Remova o lançamento e lance de novo.",
};

export function serveSettlementUpdate(
  answer: (id: string, body: UpdateSettlementBody) => Settlement | Failure,
): { bodies: UpdateSettlementBody[]; ids: string[] } {
  const record = { bodies: [] as UpdateSettlementBody[], ids: [] as string[] };
  server.use(
    http.patch("/settlements/{id}", async ({ params, request, response }) => {
      const body = (await request.json()) as UpdateSettlementBody;
      record.bodies.push(body);
      record.ids.push(params.id);
      const result = answer(params.id, body);
      if ("status" in result) {
        return response(result.status).json(errorBody(result.code, result.message, result.field));
      }
      return response(200).json({ data: result });
    }),
  );
  return record;
}

export function serveTransaction(read: (id: string) => VersionedTransaction | ReadFailure): void {
  server.use(
    http.get("/transactions/{id}", ({ params, response }) => {
      const result = read(params.id);
      if ("status" in result) {
        return response(result.status).json(errorBody(result.code, result.message));
      }
      return response(200).json({ data: result });
    }),
  );
}

export function serveTransactionUpdate(
  answer: (id: string, body: UpdateTransactionBody) => VersionedTransaction | Failure,
): { bodies: UpdateTransactionBody[]; ids: string[] } {
  const record = { bodies: [] as UpdateTransactionBody[], ids: [] as string[] };
  server.use(
    http.patch("/transactions/{id}", async ({ params, request, response }) => {
      const body = (await request.json()) as UpdateTransactionBody;
      record.bodies.push(body);
      record.ids.push(params.id);
      const result = answer(params.id, body);
      if ("status" in result) {
        return response(result.status).json(errorBody(result.code, result.message, result.field));
      }
      return response(200).json({ data: result });
    }),
  );
  return record;
}
