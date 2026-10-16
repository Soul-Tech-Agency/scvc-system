import { http } from "./http";

export const handlers = [
  http.get("/health", ({ response }) =>
    response(200).json({ data: { status: "ok" } }),
  ),
  http.get("/company-exports", ({ response }) =>
    response(200).json({ data: [], meta: { page: 1, per_page: 100, total: 0 } }),
  ),
  http.get("/fiscal-profile", ({ response }) =>
    response(404).json({ error: { code: "not_found", message: "Registro não encontrado.", field: null } }),
  ),
];
