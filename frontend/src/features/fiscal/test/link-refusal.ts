import { HttpResponse, http } from "msw";

import { API_URL } from "@/test/msw/http";

export const LINK_NOT_ALLOWED_MESSAGE =
  "Quem só pode importar notas não pode ligá-las a uma operação. Envie a nota sem a operação; a ligação é feita depois, na tela da nota, por quem pode ligar notas.";

export function linkNotAllowedHandler() {
  return http.post(`${API_URL}/invoices`, () =>
    HttpResponse.json(
      { error: { code: "invoice_link_not_allowed", message: LINK_NOT_ALLOWED_MESSAGE, field: "operation_id" } },
      { status: 403 },
    ),
  );
}
