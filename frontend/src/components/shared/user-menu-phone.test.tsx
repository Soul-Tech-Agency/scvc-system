import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { UserMenu, accountContactOf } from "./user-menu";

describe("UserMenu for an account without e-mail", () => {
  it("shows the celular under the name", async () => {
    render(<UserMenu name="Ana Souza" email={null} phone="+5514999991111" onSignOut={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Ana" }));

    expect(screen.getByText("(14) 99999-1111")).toBeInTheDocument();
  });

  it("prefers the e-mail when there is one", () => {
    expect(accountContactOf("ana@fazenda.com.br", "+5514999991111")).toBe("ana@fazenda.com.br");
    expect(accountContactOf(null, "+5514999991111")).toBe("(14) 99999-1111");
    expect(accountContactOf(null, null)).toBe("");
  });
});
