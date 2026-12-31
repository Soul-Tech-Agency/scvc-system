import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { UpdateTransactionBody, VersionedTransaction } from "../api/correction-contract";

export type Failure = { status: 400 | 403 | 404 | 409 | 422 | 500; code: string; message: string; field?: string };
export type ReadFailure = { status: 400 | 403 | 404 | 500; code: string; message: string };

export const CONTRACT_MESSAGES = {
  conflict: "O registro foi alterado por outra pessoa. Atualize e tente de novo.",
  forbidden: "Você não tem permissão para esta ação.",
  notFound: "Registro não encontrado.",
  fromSettlement: "Este lançamento é de uma baixa: estorne a baixa e registre outra.",
  editEnded:
    "Conta, valor, data e entrada ou saída de um lançamento não são mais corrigidos. Estorne o lançamento e registre outro.",
};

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
