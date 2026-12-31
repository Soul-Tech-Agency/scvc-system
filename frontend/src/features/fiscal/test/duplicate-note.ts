import { errorBody } from "@/test/factories";

export const SERVER_CONFLICT_MESSAGE =
  "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.";

export const ANY_OPERATION = "a uma compra, venda ou frete";

export const ALREADY_IN_SYSTEM = `Esta nota já está no sistema. Abra a nota na lista e use “Editar” para ligar ${ANY_OPERATION}.`;

export const ASK_WHO_EDITS = `Esta nota já está no sistema. Peça a quem pode editar notas para ligar ${ANY_OPERATION}.`;

export function duplicateNote(): Response {
  return Response.json(errorBody("conflict", SERVER_CONFLICT_MESSAGE), { status: 409 });
}
