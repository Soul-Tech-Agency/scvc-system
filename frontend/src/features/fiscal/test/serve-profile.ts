import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { aFiscalProfile } from "./factories";
import { served, type Served } from "./helpers";

export type Profile = ReturnType<typeof aFiscalProfile>;

export function serveProfile(initial: Profile | null, { issued = 0 }: { issued?: number } = {}) {
  let current = initial;
  const record: Served = served();
  server.use(
    http.get("/fiscal-profile", ({ response }) =>
      current
        ? response(200).json({ data: current })
        : response(404).json(errorBody("not_found", "Registro não encontrado.")),
    ),
    http.get("/invoices", ({ response }) =>
      response(200).json({ data: [], meta: { page: 1, per_page: 1, total: issued } }),
    ),
    http.patch("/fiscal-profile", async ({ request, response }) => {
      const body = await request.json();
      record.bodies.push(body);
      current = { ...(current ?? aFiscalProfile({ certificate: null })), ...body } as Profile;
      return response(200).json({ data: current });
    }),
  );
  return {
    record,
    set: (next: Profile | null) => {
      current = next;
    },
  };
}
