import { describe, expect, it } from "vitest";

import { aCompany, aUser, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { setActiveCompanyId } from "@/lib/active-company";

import {
  COMPANIES_PAGE_SIZE,
  fetchCompanies,
  fetchCompany,
  fetchHasActiveExports,
  fetchHasRemovedCompanies,
  fetchMe,
} from "./queries";

describe("account queries", () => {
  it("reads the logged-in user", async () => {
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser() })));

    await expect(fetchMe()).resolves.toMatchObject({ name: "Lauro Nunes Tavares" });
  });

  it("lists up to 100 of the user's companies", async () => {
    let perPage: string | null = null;
    server.use(
      http.get("/companies", ({ request, response }) => {
        perPage = new URL(request.url).searchParams.get("per_page");
        return response(200).json(pageOf([aCompany()]));
      }),
    );

    await expect(fetchCompanies()).resolves.toHaveLength(1);
    expect(perPage).toBe(String(COMPANIES_PAGE_SIZE));
  });

  it("reads a company with its own id in X-Company-Id, whatever is stored", async () => {
    setActiveCompanyId("stored");
    let header: string | null = null;
    server.use(
      http.get("/company", ({ request, response }) => {
        header = request.headers.get("X-Company-Id");
        return response(200).json({ data: aCompany({ id: "asked" }) });
      }),
    );

    await expect(fetchCompany("asked")).resolves.toMatchObject({ id: "asked" });
    expect(header).toBe("asked");
  });
});

describe("the shell's entries for companies that are gone", () => {
  it("asks for one removed company and tells whether there is any", async () => {
    const seen: URLSearchParams[] = [];
    server.use(
      http.get("/companies", ({ request, response }) => {
        const params = new URL(request.url).searchParams;
        seen.push(params);
        return response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 2 } });
      }),
    );

    await expect(fetchHasRemovedCompanies()).resolves.toBe(true);
    expect(seen[0]?.get("removed")).toBe("true");
    expect(seen[0]?.get("per_page")).toBe("1");
  });

  it("has no removed company when the total is 0", async () => {
    server.use(
      http.get("/companies", ({ response }) =>
        response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } }),
      ),
    );

    await expect(fetchHasRemovedCompanies()).resolves.toBe(false);
  });

  it("offers the exports only while one is being built or is ready", async () => {
    const exportOf = (status: "building" | "ready" | "expired") => ({
      id: `01960000-0000-7000-8000-00000000e${status.length}`,
      company_name: "Fazenda Santa Rita",
      status,
    });
    server.use(
      http.get("/company-exports", ({ response }) =>
        response(200).json(pageOf([exportOf("expired")])),
      ),
    );
    await expect(fetchHasActiveExports()).resolves.toBe(false);

    server.use(
      http.get("/company-exports", ({ response }) =>
        response(200).json(pageOf([exportOf("expired"), exportOf("building")])),
      ),
    );
    await expect(fetchHasActiveExports()).resolves.toBe(true);
  });
});
