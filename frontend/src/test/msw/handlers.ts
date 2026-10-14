import { http } from "./http";

export const handlers = [
  http.get("/health", ({ response }) =>
    response(200).json({ data: { status: "ok" } }),
  ),
];
