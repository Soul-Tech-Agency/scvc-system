import type { Company } from "@/lib/account/queries";
import { aCompany, aUser } from "@/test/factories";
import { aCanceledRequest, aPurgeRequest, aScheduledPurge } from "@/test/party-factories";

import { http } from "./http";
import { server } from "./server";

type Target = { kind: "active" } | { kind: "removed"; id: string };

export type PurgeServer = {
  company: Company;
  removed: Company[];
  requests: { target: Target; body: unknown }[];
  confirmations: unknown[];
  cancels: Target[];
  reads: { company: number; removed: number };
};

type Options = {
  company?: Company;
  removed?: Company[];
  me?: ReturnType<typeof aUser>;
  scheduleOnConfirm?: boolean;
};

function withPurge(company: Company, purge: Company["purge"]): Company {
  return { ...company, purge };
}

export function servePurgeApi({
  company = aCompany({ id: "c1" }),
  removed = [],
  me = aUser(),
  scheduleOnConfirm = true,
}: Options = {}): PurgeServer {
  const state: PurgeServer = {
    company,
    removed,
    requests: [],
    confirmations: [],
    cancels: [],
    reads: { company: 0, removed: 0 },
  };
  const targets = new Map<string, Target>();
  const fallbackTarget: Target = { kind: "active" };
  let issued = 0;

  const issue = (target: Target, channel: "email" | "whatsapp") => {
    issued += 1;
    const id = `p${issued}`;
    targets.set(id, target);
    return aPurgeRequest({
      id,
      channel,
      company_id: target.kind === "active" ? state.company.id : target.id,
    });
  };

  const setRemoved = (id: string, purge: Company["purge"]) => {
    state.removed = state.removed.map((item) => (item.id === id ? withPurge(item, purge) : item));
  };

  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: me })),
    http.get("/company", ({ response }) => {
      state.reads.company += 1;
      return response(200).json({ data: state.company });
    }),
    http.get("/companies", ({ request, response }) => {
      if (new URL(request.url).searchParams.get("removed") === "true") {
        state.reads.removed += 1;
        return response(200).json({
          data: state.removed,
          meta: { page: 1, per_page: 100, total: state.removed.length },
        });
      }
      return response(200).json({
        data: [state.company],
        meta: { page: 1, per_page: 100, total: 1 },
      });
    }),
    http.post("/company/purge", async ({ request, response }) => {
      const body = await request.json();
      const target: Target = { kind: "active" };
      state.requests.push({ target, body });
      return response(202).json({ data: issue(target, body.channel) });
    }),
    http.post("/companies/{id}/purge", async ({ params, request, response }) => {
      const body = await request.json();
      const target: Target = { kind: "removed", id: params.id };
      state.requests.push({ target, body });
      return response(202).json({ data: issue(target, body.channel) });
    }),
    http.post("/auth/company-purge-confirmations", async ({ request, response }) => {
      const body = await request.json();
      state.confirmations.push(body);
      const target = targets.get(body.purge_request_id) ?? fallbackTarget;
      if (scheduleOnConfirm && target) {
        if (target.kind === "active") state.company = withPurge(state.company, aScheduledPurge());
        else setRemoved(target.id, aScheduledPurge());
      }
      return response(200).json({ data: { purge_request_id: body.purge_request_id } });
    }),
    http.post("/company/purge/cancel", ({ response }) => {
      state.cancels.push({ kind: "active" });
      state.company = withPurge(state.company, null);
      return response(200).json({ data: aCanceledRequest({ company_id: state.company.id }) });
    }),
    http.post("/companies/{id}/purge/cancel", ({ params, response }) => {
      state.cancels.push({ kind: "removed", id: params.id });
      setRemoved(params.id, null);
      return response(200).json({ data: aCanceledRequest({ company_id: params.id }) });
    }),
  );
  return state;
}
