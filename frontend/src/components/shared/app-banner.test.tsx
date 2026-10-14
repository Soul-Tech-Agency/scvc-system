import { act, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";

import { AppBanner } from "./app-banner";

const OFFLINE_TEXT =
  "Sem conexão com a internet. Você pode ver o que já carregou, mas não pode salvar.";

function setOnline(online: boolean) {
  vi.spyOn(window.navigator, "onLine", "get").mockReturnValue(online);
}

describe("AppBanner", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("takes no space when online and empty", () => {
    setOnline(true);
    const { container } = render(<AppBanner />);

    expect(container).toBeEmptyDOMElement();
  });

  it("shows the connection notice while offline and hides it when back", () => {
    setOnline(true);
    render(<AppBanner />);

    setOnline(false);
    act(() => {
      window.dispatchEvent(new Event("offline"));
    });
    expect(screen.getByRole("status")).toHaveTextContent(OFFLINE_TEXT);

    setOnline(true);
    act(() => {
      window.dispatchEvent(new Event("online"));
    });
    expect(screen.queryByRole("status")).not.toBeInTheDocument();
  });

  it("renders the notices given to it", () => {
    setOnline(true);
    render(
      <AppBanner>
        <p>Aviso da companhia</p>
      </AppBanner>,
    );

    expect(screen.getByText("Aviso da companhia")).toBeInTheDocument();
  });
});
