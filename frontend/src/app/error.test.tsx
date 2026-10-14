import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import ErrorPage from "./error";

describe("error page", () => {
  it("shows the server error state and retries the segment", async () => {
    const retry = vi.fn();
    render(<ErrorPage error={new Error("boom")} retry={retry} />);

    expect(screen.getByRole("main")).toHaveAttribute("id", "conteudo");
    expect(
      screen.getByRole("heading", { level: 1, name: "Não foi possível carregar" }),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(retry).toHaveBeenCalledTimes(1);
  });
});
