import { act, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { BareShell } from "./bare-shell";

function renderShell() {
  return render(
    <BareShell userMenu={<button type="button">Luan</button>}>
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
    expect(header).toHaveTextContent("Management");
    expect(within(header).getByRole("button", { name: "Luan" })).toBeInTheDocument();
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
});
