import { createOpenApiHttp } from "openapi-msw";

import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import type { PartnerPaths } from "../api/paths";
import type {
  EligibleSeller,
  Linkable,
  PartnerContract,
  PartnerContractListItem,
  SellerBalance,
  SellerOption,
} from "../api/types";

export const partnerHttp = createOpenApiHttp<PartnerPaths>({ baseUrl: API_URL });

export type Served = { queries: URLSearchParams[]; bodies: unknown[] };

const NOT_FOUND = { error: { code: "not_found", message: "Registro não encontrado.", field: null } };

export function servePartnerContracts(rows: PartnerContractListItem[], total?: number): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    partnerHttp.get("/partner-contracts", ({ request, response }) => {
      const query = new URL(request.url).searchParams;
      record.queries.push(query);
      return response(200).json({
        data: rows,
        meta: { page: Number(query.get("page") ?? 1), per_page: Number(query.get("per_page") ?? 20), total: total ?? rows.length },
      });
    }),
  );
  return record;
}

export function servePartnerContract(contract: PartnerContract): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    partnerHttp.get("/partner-contracts/{id}", ({ params, response }) =>
      (params as { id?: string }).id === contract.id ? response(200).json({ data: contract }) : response(404).json(NOT_FOUND),
    ),
  );
  return record;
}

export function serveNextNumber(number: string): void {
  server.use(partnerHttp.get("/partner-contracts/next-number", ({ response }) => response(200).json({ data: { number } })));
}

export function serveSellers(rows: SellerOption[]): void {
  server.use(partnerHttp.get("/partner-contracts/sellers", ({ response }) => response(200).json({ data: rows })));
}

export function serveEligibleSellers(rows: EligibleSeller[]): void {
  server.use(
    partnerHttp.get("/partner-contracts/eligible-sellers", ({ response }) => response(200).json({ data: rows })),
  );
}

export function serveSellerBalance(balance: SellerBalance | null): Served {
  const record: Served = { queries: [], bodies: [] };
  server.use(
    partnerHttp.get("/partner-contracts/seller-balance", ({ request, response }) => {
      record.queries.push(new URL(request.url).searchParams);
      return response(200).json({ data: balance });
    }),
  );
  return record;
}

export function serveLinkable(linkable: Linkable): void {
  server.use(partnerHttp.get("/partner-contracts/linkable", ({ response }) => response(200).json({ data: linkable })));
}
