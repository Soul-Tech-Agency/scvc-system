import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { AccessKey } from "./access-key";

const KEY = "35261011222333000181550010000000121000000120";

describe("AccessKey", () => {
  it("shows the key in groups of four, selectable, in a monospaced font", () => {
    render(<AccessKey value={KEY} />);

    const text = screen.getByText("3526 1011 2223 3300 0181 5500 1000 0000 1210 0000 0120");
    expect(text).toHaveClass("font-mono", "select-all");
  });

  it("copies the digits and says so for three seconds", async () => {
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText");
    render(<AccessKey value={KEY} />);

    await user.click(screen.getByRole("button", { name: "Copiar chave de acesso" }));

    expect(writeText).toHaveBeenCalledWith(KEY);
    expect(await screen.findByRole("button", { name: "Copiado chave de acesso" })).toHaveTextContent(
      "Copiado",
    );
     expect(screen.getByRole("status")).toHaveTextContent("Chave de acesso copiada.");
  });

  it("shows the Check icon while copied and goes back to Copiar after three seconds", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      render(<AccessKey value={KEY} />);
      const button = screen.getByRole("button", { name: "Copiar chave de acesso" });
      expect(button.querySelector("svg.lucide-copy")).toBeInTheDocument();

      await user.click(button);

      const copied = await screen.findByRole("button", { name: "Copiado chave de acesso" });
      expect(copied.querySelector("svg.lucide-check")).toBeInTheDocument();
      act(() => {
        vi.advanceTimersByTime(3_000);
      });
      expect(screen.getByRole("button", { name: "Copiar chave de acesso" })).toHaveTextContent("Copiar");
    } finally {
      vi.useRealTimers();
    }
  });

  it("says nothing was copied when the clipboard refuses", async () => {
    const user = userEvent.setup();
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValueOnce(new Error("denied"));
    render(<AccessKey value={KEY} />);

    await user.click(screen.getByRole("button", { name: "Copiar chave de acesso" }));

    expect(screen.getByRole("button", { name: "Copiar chave de acesso" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toBeEmptyDOMElement();
  });

  it("shows the dash for a note without a key", () => {
    const { container } = render(<AccessKey value={null} />);

    expect(container).toHaveTextContent("—não informado");
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});
