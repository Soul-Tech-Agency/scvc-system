import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { renderPage } from "@/features/inventory/test/helpers";
import { aCompany } from "@/test/factories";
import { restrictedTo } from "@/test/render";

import OldExitsRoute, { metadata } from "./page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

describe("the old exits route", () => {
  it("doesn't exist for a farm, and asks nothing", () => {
    const { queryClient } = renderPage(<OldExitsRoute />, { company: aCompany({ kind: "farm" }) });

    expect(screen.getByRole("heading", { name: "Esta área não existe para a sua companhia" })).toBeInTheDocument();
    expect(queryClient.getQueryCache().getAll()).toEqual([]);
  });

  it("is the page of the old exits in a cerealista", () => {
    renderPage(<OldExitsRoute />, { membership: restrictedTo("harvest:read") });

    expect(metadata.title).toBe("Saídas antigas e a safra");
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });
});
