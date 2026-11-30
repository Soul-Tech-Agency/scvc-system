import { screen, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { resetNavigation, router, setLocation } from "@/test/navigation";
import { renderInCompany, restrictedTo } from "@/test/render";

import { renderPage } from "../test/helpers";
import { ContractsPage } from "./contracts-page";
import { ContractsTabs } from "./contracts-tabs";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

describe("ContractsTabs", () => {
  beforeEach(() => {
    resetNavigation();
    setLocation("/comercial/contratos/servico");
  });

  it("shows Compra e venda and Prestação de serviço to a member who reads both", () => {
    renderInCompany(<ContractsTabs />);
    const nav = screen.getByRole("navigation", { name: "Contratos" });
    expect(nav).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Compra e venda" })).toHaveAttribute("href", "/comercial/contratos");
    expect(screen.getByRole("link", { name: "Prestação de serviço" })).toHaveAttribute("aria-current", "page");
  });

  it("is not drawn on a farm", () => {
    renderInCompany(<ContractsTabs />, { company: aCompany({ kind: "farm" }) });
    expect(screen.queryByRole("navigation", { name: "Contratos" })).not.toBeInTheDocument();
  });

  it("is not drawn for a member who reads only one list", () => {
    renderInCompany(<ContractsTabs />, { membership: restrictedTo("contract:read") });
    expect(screen.queryByRole("navigation", { name: "Contratos" })).not.toBeInTheDocument();
  });

  it("sends a member who reads only service contracts to their list", async () => {
    renderPage(<ContractsPage />, { membership: restrictedTo("service_contract:read") });
    await waitFor(() => expect(router.replace).toHaveBeenCalledWith("/comercial/contratos/servico"));
  });
});
