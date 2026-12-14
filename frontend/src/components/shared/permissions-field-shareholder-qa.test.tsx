import { screen } from "@testing-library/react";
import { useState } from "react";
import { describe, expect, it } from "vitest";

import { renderWithProviders } from "@/test/render";

import { PermissionsField, permissionRows } from "./permissions-field";

const CATALOG = [
  "partner:read",
  "partner:create",
  "shared_account:use",
  "shareholder_account:read",
  "shareholder_account:post",
];

function Controlled({ initial = [] as string[] }) {
  const [value, setValue] = useState<string[]>(initial);
  return <PermissionsField catalog={CATALOG} value={value} onChange={setValue} />;
}

describe("the permission grid and the owner-granted permissions", () => {
  it("never draws a row for them, so integration keys and members never get a raw resource line", () => {
    expect(permissionRows(CATALOG, []).map((row) => row.resource)).toEqual(["partner"]);
  });

  it("renders only the partner row and no checkbox for the sócio permissions", () => {
    renderWithProviders(<Controlled />);
    expect(screen.getByRole("row", { name: /Parceiros/ })).toBeInTheDocument();
    expect(screen.queryByRole("row", { name: /shareholder_account|conta corrente/i })).not.toBeInTheDocument();
    expect(screen.queryByRole("checkbox", { name: /conta corrente de sócios/i })).not.toBeInTheDocument();
  });
});
