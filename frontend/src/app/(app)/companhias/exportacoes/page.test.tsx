import { isValidElement } from "react";
import { describe, expect, it } from "vitest";

import { FreshPage } from "@/components/shared/fresh-page";
import { CompanyExportsPage } from "@/features/data_export/components/company-exports-page";

import CompanyExportsRoute, { metadata } from "./page";

describe("the company exports route", () => {
  it("titles the page Dados exportados", () => {
    expect(metadata.title).toBe("Dados exportados");
  });

  it("shows the company exports page, starting fresh", () => {
    const route = CompanyExportsRoute();
    expect(route.type).toBe(FreshPage);
    const child = route.props.children;
    expect(isValidElement(child) && child.type).toBe(CompanyExportsPage);
  });
});
