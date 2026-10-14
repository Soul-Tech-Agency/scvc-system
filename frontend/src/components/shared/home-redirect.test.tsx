import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { HomeRedirect } from "./home-redirect";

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
