import { isValidElement } from "react";
import { describe, expect, it } from "vitest";

import { FreshPage } from "@/components/shared/fresh-page";
import { ActiveCompanyHome } from "@/components/shared/home-redirect";
import { ContractsSummaryHome } from "@/features/finance/components/unsigned-contracts-card";
import { IncompletePartnersCard } from "@/features/party/components/incomplete-partners-card";

import HomePage from "./page";

describe("the home route", () => {
  it("shows the Resumo, starting fresh, with the incomplete partners card in its attention grid", () => {
    const route = HomePage();
    expect(route.type).toBe(FreshPage);
    const summary = route.props.children;
    expect(isValidElement(summary) && summary.type).toBe(ContractsSummaryHome);
    if (!isValidElement<{ fallback: unknown; attention: unknown }>(summary)) return;
    const { fallback, attention } = summary.props;
    expect(isValidElement(fallback) && fallback.type).toBe(ActiveCompanyHome);
    expect(isValidElement(attention) && attention.type).toBe(IncompletePartnersCard);
  });
});
