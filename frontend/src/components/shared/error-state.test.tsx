import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { ErrorAlert, ErrorState } from "./error-state";

describe("ErrorState", () => {
  it("shows the server error texts and retries", async () => {
    const onRetry = vi.fn();
    render(<ErrorState onRetry={onRetry} />);

    expect(
      screen.getByRole("heading", { level: 1, name: "Não foi possível carregar" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Tente de novo. Se continuar, avise quem cuida do sistema."),
    ).toBeInTheDocument();

    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(onRetry).toHaveBeenCalledTimes(1);
  });
});

describe("ErrorAlert", () => {
  it("shows the API's message and retries", async () => {
    const onRetry = vi.fn();
    render(
      <ErrorAlert
        message="Sem conexão com o servidor. Confira a internet e tente de novo."
        onRetry={onRetry}
      />,
    );

    expect(screen.getByRole("status")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );

    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(onRetry).toHaveBeenCalledTimes(1);
  });
});
