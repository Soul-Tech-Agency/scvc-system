import { describe, expect, it } from "vitest";

import { CompanyExportsPage } from "@/features/data_export/components/company-exports-page";

import CompanyExportsRoute, { metadata } from "./page";

describe("the company exports route", () => {
  it("titles the page Dados exportados", () => {
    expect(metadata.title).toBe("Dados exportados");
  });

  it("shows the company exports page", () => {
    expect(CompanyExportsRoute().type).toBe(CompanyExportsPage);
  });
});
