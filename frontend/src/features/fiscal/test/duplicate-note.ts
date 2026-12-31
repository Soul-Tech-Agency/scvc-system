import { errorBody } from "@/test/factories";

export const SERVER_CONFLICT_MESSAGE =
  "Este registro já existe ou foi alterado por outra pessoa. Atualize e tente novamente.";

export const ALREADY_IN_SYSTEM =
  "Esta nota já está no sistema. Abra a nota na lista e use «Editar» para ligar à compra.";

export const ASK_WHO_EDITS = "Esta nota já está no sistema. Peça a quem pode editar notas para ligar à compra.";

export function duplicateNote(): Response {
  return Response.json(errorBody("conflict", SERVER_CONFLICT_MESSAGE), { status: 409 });
}
