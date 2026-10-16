import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { aCompany } from "@/test/factories";
import { renderInCompany } from "@/test/render";

import WeighingLayout from "./layout";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

describe("weighing layout", () => {
  it("shows the page to a grain merchant", () => {
    renderInCompany(
      <WeighingLayout>
        <h1>Tickets</h1>
      </WeighingLayout>,
      { company: aCompany({ kind: "grain_merchant" }) },
    );

    expect(screen.getByRole("heading", { level: 1, name: "Tickets" })).toBeInTheDocument();
  });

  it("shows the 'not available' state, without the page, to a farm", () => {
    renderInCompany(
      <WeighingLayout>
        <h1>Tickets</h1>
      </WeighingLayout>,
      { company: aCompany({ kind: "farm" }) },
    );

    expect(screen.getByRole("heading", { level: 1, name: "Esta área não existe para a sua companhia" })).toBeInTheDocument();
    expect(screen.getByText("Ela não faz parte do tipo de companhia que você usa.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar ao início" })).toHaveAttribute("href", "/");
    expect(screen.queryByRole("heading", { name: "Tickets" })).not.toBeInTheDocument();
  });
});
