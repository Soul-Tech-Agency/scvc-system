import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { aCompany } from "@/test/factories";

import { ActiveCompanyHome, HomeRedirect } from "./home-redirect";

const { replace } = vi.hoisted(() => ({ replace: vi.fn() }));

vi.mock("next/navigation", () => ({
  useRouter: () => ({ replace }),
}));

describe("HomeRedirect", () => {
  it("goes to the first menu item the member sees", () => {
    render(
      <HomeRedirect
        kind="farm"
        membership={{ role: "restricted", permissions: ["partner:read"] }}
      />,
    );

    expect(replace).toHaveBeenCalledWith("/parceiros");
  });

  it("goes to Dados da companhia when nothing else is visible", () => {
    replace.mockClear();
    render(
      <HomeRedirect kind="farm" membership={{ role: "restricted", permissions: [] }} />,
    );

    expect(replace).toHaveBeenCalledWith("/companhia");
  });
});

describe("ActiveCompanyHome", () => {
  it("redirects by the active company's kind and membership", () => {
    replace.mockClear();
    render(
      <ActiveCompanyProvider
        value={{
          company: aCompany({ kind: "farm" }),
          membership: { member_id: "m1", role: "restricted", permissions: [] },
        }}
      >
        <ActiveCompanyHome />
      </ActiveCompanyProvider>,
    );

    expect(replace).toHaveBeenCalledWith("/companhia");
  });

  it("does nothing without an active company", () => {
    replace.mockClear();
    render(<ActiveCompanyHome />);

    expect(replace).not.toHaveBeenCalled();
  });
});
