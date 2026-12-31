import { describe, expect, it } from "vitest";

import {
  aHarvest,
  aMovement,
  aPartnerDetail,
  aPartnerListItem,
  aProduct,
  aStockBalance,
  aTicketFreight,
  anIncompletePartner,
  errorBody,
  pageOf,
} from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { fetchTicketFreight, ticketFreightKeys } from "./freights";
import { fetchHarvest, fetchHarvests, harvestKeys, harvestText } from "./harvests";
import { movementKeys, reverseMovement } from "./movements";
import { PARTNER_TYPE_LABELS, fetchPartner, fetchPartners, partnerKeys } from "./partners";
import { fetchProduct, fetchProducts, productKeys } from "./products";
import { fetchStockBalances, stockBalanceKeys } from "./stock-balances";

const OTHER_COMPANY = "01960000-0000-7000-8000-0000000000c9";

describe("harvestText", () => {
  it("says the word once, whatever the harvest is called", () => {
    expect(harvestText("Soja 2025/26")).toBe("safra Soja 2025/26");
    expect(harvestText("Safra 25/26")).toBe("Safra 25/26");
    expect(harvestText("Safrinha 2026")).toBe("safra Safrinha 2026");
    expect(harvestText("Milho 2026", "Safra")).toBe("Safra Milho 2026");
  });
});

describe("record keys", () => {
  it("scope every list and detail under the record, so a mutation can invalidate them all", () => {
    expect(partnerKeys.list({ search: "jo" })).toEqual(["partners", "list", { search: "jo" }]);
    expect(partnerKeys.list({}, { companyId: OTHER_COMPANY })).toEqual([
      "partners",
      "list",
      { companyId: OTHER_COMPANY },
    ]);
    expect(productKeys.detail("p1")).toEqual(["products", "detail", "p1", {}]);
    expect(harvestKeys.lists()).toEqual(["harvests", "list"]);
    expect(movementKeys.detail("m1")).toEqual(["movements", "detail", "m1", {}]);
    expect(stockBalanceKeys.list({ product_id: "p1" })[0]).toBe("stock-balances");
    for (const keys of [partnerKeys, productKeys, harvestKeys, movementKeys, stockBalanceKeys]) {
      expect(keys.lists().slice(0, keys.all.length)).toEqual([...keys.all]);
    }
  });

  it("names the partner types in pt-BR", () => {
    expect(PARTNER_TYPE_LABELS).toEqual({
      customer: "Cliente",
      producer: "Produtor",
      carrier: "Transportadora",
      grain_merchant: "Cerealista",
      driver: "Motorista",
      broker: "Corretor",
      employee: "Funcionário",
      supplier: "Fornecedor",
    });
  });
});

describe("record fetchers", () => {
  it("read lists with their filters, in the active company or the one given", async () => {
    const seen: { path: string; query: string; company: string | null }[] = [];
    const record = (request: Request) => {
      const url = new URL(request.url);
      seen.push({ path: url.pathname, query: url.search, company: request.headers.get("X-Company-Id") });
    };
    server.use(
      http.get("/partners", ({ request, response }) => {
        record(request);
        return response(200).json(pageOf([aPartnerListItem()]));
      }),
      http.get("/products", ({ request, response }) => {
        record(request);
        return response(200).json(pageOf([aProduct()]));
      }),
      http.get("/harvests", ({ request, response }) => {
        record(request);
        return response(200).json(pageOf([aHarvest()]));
      }),
      http.get("/stock-balances", ({ request, response }) => {
        record(request);
        return response(200).json(pageOf([aStockBalance()]));
      }),
    );

    await fetchPartners({ type: "producer", search: "jo" });
    await fetchProducts({ category: "grain" }, { companyId: OTHER_COMPANY });
    await fetchHarvests({ crop: "soybean", per_page: 100 });
    const balances = await fetchStockBalances({ product_id: "p1", company_stock: true });

    expect(seen).toEqual([
      { path: "/partners", query: "?type=producer&search=jo", company: null },
      { path: "/products", query: "?category=grain", company: OTHER_COMPANY },
      { path: "/harvests", query: "?crop=soybean&per_page=100", company: null },
      { path: "/stock-balances", query: "?product_id=p1&company_stock=true", company: null },
    ]);
    expect(balances.data).toEqual([aStockBalance()]);
  });

  it("read one record by its id", async () => {
    server.use(
      http.get("/partners/{id}", ({ response }) => response(200).json({ data: aPartnerDetail() })),
      http.get("/products/{id}", ({ response }) => response(200).json({ data: aProduct() })),
      http.get("/harvests/{id}", ({ response }) => response(200).json({ data: aHarvest() })),
    );

    expect(await fetchPartner("b1")).toEqual(aPartnerDetail());
    expect(await fetchProduct("d1")).toEqual(aProduct());
    expect(await fetchHarvest("f1")).toEqual(aHarvest());
  });

  it("reverses a movement with no body and answers the reversed movement", async () => {
    const reversed = aMovement({ reversed_by_id: "01960000-0000-7000-8000-000000000102" });
    let body: string | null = "unread";
    server.use(
      http.post("/movements/{id}/reverse", async ({ request, response }) => {
        body = await request.text();
        return response(200).json({ negative_balances: [], data: reversed });
      }),
    );

    expect(await reverseMovement(reversed.id)).toEqual(reversed);
    expect(body).toBe("");
    await reverseMovement(reversed.id, false, "Lançada por engano");
    expect(JSON.parse(body ?? "")).toEqual({ reason: "Lançada por engano" });
  });

  it("turns an API refusal into an ApiError", async () => {
    server.use(
      http.post("/movements/{id}/reverse", ({ response }) =>
        response(422).json(errorBody("movement_not_reversible", "Este movimento não pode ser estornado.")),
      ),
    );

    await expect(reverseMovement("m1")).rejects.toMatchObject({
      status: 422,
      code: "movement_not_reversible",
    });
  });

  it("reads only the incomplete partners when asked", async () => {
    const seen: string[] = [];
    server.use(
      http.get("/partners", ({ request, response }) => {
        seen.push(new URL(request.url).search);
        return response(200).json(pageOf([aPartnerListItem(anIncompletePartner())], 1));
      }),
    );

    const page = await fetchPartners({ incomplete: true, per_page: 1 });

    expect(seen).toEqual(["?incomplete=true&per_page=1"]);
    expect(page.data[0]).toMatchObject({ document: null, incomplete: true, missing_fields: ["document", "phone"] });
  });

  it("finds the freight of a ticket by the first item of its list, or none", async () => {
    const seen: string[] = [];
    const freight = aTicketFreight();
    server.use(
      http.get("/freights", ({ request, response }) => {
        const url = new URL(request.url);
        seen.push(url.search);
        const found = url.searchParams.get("ticket_id") === freight.ticket_id;
        return response(200).json(pageOf(found ? [freight] : [], 1));
      }),
    );

    expect(await fetchTicketFreight("01960000-0000-7000-8000-0000000000e1")).toEqual(freight);
    expect(await fetchTicketFreight("01960000-0000-7000-8000-0000000000e2")).toBeNull();
    expect(seen[0]).toBe("?ticket_id=01960000-0000-7000-8000-0000000000e1&per_page=1");
    expect(ticketFreightKeys.detail("t1")).toEqual(["ticket-freight", "t1"]);
  });
});
