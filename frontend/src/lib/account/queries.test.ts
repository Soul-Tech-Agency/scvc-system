import { describe, expect, it } from "vitest";

import { aCompany, aUser, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { setActiveCompanyId } from "@/lib/active-company";

import { COMPANIES_PAGE_SIZE, fetchCompanies, fetchCompany, fetchMe } from "./queries";

describe("account queries", () => {
  it("reads the logged-in user", async () => {
    server.use(http.get("/me", ({ response }) => response(200).json({ data: aUser() })));

    await expect(fetchMe()).resolves.toMatchObject({ name: "Luan Vinicius Dias" });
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
