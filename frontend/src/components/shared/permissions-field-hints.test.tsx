import { screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";

import { renderWithProviders } from "@/test/render";
import { setViewportWidth } from "@/test/match-media";

import { PermissionsField } from "./permissions-field";

const HINT = "Pedir e acompanhar. Remover cancela o pedido. Não mostra preços.";

vi.mock("@/lib/permissions", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/permissions")>();
  return {
    ...actual,
    resourceHint: (resource: string) => (resource === "purchase_request" ? HINT : null),
  };
});

const CATALOG = ["purchase_request:read", "purchase_request:delete", "partner:read", "employee_payment:delete"];

describe("PermissionsField hint lines", () => {
  it("writes the hint under the resource and ties it to the row's checkboxes", () => {
    renderWithProviders(<PermissionsField catalog={CATALOG} value={[]} onChange={vi.fn()} />);

    const hint = screen.getByText(HINT);
    const row = screen.getByRole("checkbox", { name: "Marcar linha purchase_request" });
    expect(row).toHaveAttribute("aria-describedby", hint.id);
    expect(screen.getByRole("checkbox", { name: "Ver purchase_request" })).toHaveAccessibleDescription(HINT);
    expect(screen.getByRole("checkbox", { name: "Ver Parceiros" })).not.toHaveAttribute("aria-describedby");
  });

  it("names the third action Cancelar for the payments to employees", () => {
    renderWithProviders(<PermissionsField catalog={CATALOG} value={[]} onChange={vi.fn()} />);

    expect(screen.getByRole("checkbox", { name: "Cancelar employee_payment" })).toBeInTheDocument();
  });

  it("puts the hint under the resource name on phones, describing its group", () => {
    setViewportWidth(360);
    renderWithProviders(<PermissionsField catalog={CATALOG} value={[]} onChange={vi.fn()} />);

    expect(screen.getByRole("group", { name: "purchase_request" })).toHaveAccessibleDescription(HINT);
  });
});
