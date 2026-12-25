import { act, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { BareShell } from "./bare-shell";

function renderShell() {
  return render(
    <BareShell userMenu={<button type="button">Lauro</button>}>
      <h1>Escolher a companhia</h1>
    </BareShell>,
  );
}

describe("BareShell", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("has a header with the brand and the user menu, and no sidebar", () => {
    renderShell();

    const header = screen.getByRole("banner");
    expect(header).toHaveTextContent("SCVC Sistemas");
    expect(within(header).getByRole("button", { name: "Lauro" })).toBeInTheDocument();
    expect(screen.queryByRole("navigation")).not.toBeInTheDocument();
    expect(screen.getByRole("main")).toHaveAttribute("id", "conteudo");
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("shows the connection notice while offline", () => {
    renderShell();

    vi.spyOn(window.navigator, "onLine", "get").mockReturnValue(false);
    act(() => {
      window.dispatchEvent(new Event("offline"));
    });

    expect(screen.getByRole("status")).toHaveTextContent(
      "Sem conexão com a internet.",
    );
  });

  it("lets the way back to a long company name shrink, keeping the whole name in its title", () => {
    const name = "Cooperativa Agroindustrial dos Produtores Rurais do Vale do Rio Grande";
    render(
      <BareShell userMenu={<button type="button">Lauro</button>} activeCompanyName={name}>
        <h1>Exportações</h1>
      </BareShell>,
    );

    const back = screen.getByRole("link", { name: `Voltar para ${name}` });
    expect(back).toHaveAttribute("title", `Voltar para ${name}`);
    expect(back).toHaveClass("min-w-0", "shrink");
    expect(back).not.toHaveClass("shrink-0");
    expect(within(back).getByText(`Voltar para ${name}`)).toHaveClass("truncate");
  });
});
