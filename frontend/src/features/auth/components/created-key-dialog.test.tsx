import { act, fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { SCALE_KEY_SECRET } from "../test/integration-key-factories";
import { CreatedKeyDialog, type CreatedKey } from "./created-key-dialog";

const created: CreatedKey = { name: "Automação da balança", key: SCALE_KEY_SECRET };

function Harness({ onDone = () => undefined }: { onDone?: () => void }) {
  const [shown, setShown] = useState<CreatedKey | null>(created);
  return (
    <>
      <h1>Nova chave</h1>
      <CreatedKeyDialog
        created={shown}
        onDone={() => {
          setShown(null);
          onDone();
        }}
      />
    </>
  );
}

const copyButton = () => screen.getByRole("button", { name: "Copiar chave" });
const copiedButton = () => screen.getByRole("button", { name: "Chave copiada" });
const done = () => screen.getByRole("button", { name: "Concluir" });
const saved = () => screen.getByRole("checkbox", { name: "Guardei a chave em um lugar seguro" });

describe("CreatedKeyDialog", () => {
  it("shows the full key once, with the copy button focused", () => {
    render(<Harness />);

    const dialog = screen.getByRole("dialog", { name: "Chave criada" });
    expect(dialog).toHaveAccessibleDescription(
      "Copie a chave agora. Por segurança, ela não será mostrada de novo. Se perder, revogue esta chave e crie outra.",
    );
    expect(screen.getByText("Automação da balança")).toBeInTheDocument();
    const block = screen.getByRole("textbox", { name: "Chave de integração" });
    expect(block).toHaveValue(SCALE_KEY_SECRET);
    expect(block).toHaveAttribute("readonly");
    expect(block).toHaveClass("font-mono", "break-all");
    expect(copyButton()).toHaveFocus();
    expect(screen.queryByRole("button", { name: "Fechar" })).not.toBeInTheDocument();
  });

  it("grows the key block to the whole key, so it never scrolls inside", () => {
    const layout = { scrollHeight: 104, offsetHeight: 66, clientHeight: 64, clientWidth: 280 };
    for (const [name, value] of Object.entries(layout)) {
      Object.defineProperty(HTMLTextAreaElement.prototype, name, {
        configurable: true,
        get: () => value,
      });
    }
    try {
      render(<Harness />);

      const block = screen.getByRole("textbox", { name: "Chave de integração" });
      expect(block).toHaveStyle({ height: "106px" });
      expect(block).toHaveClass("overflow-hidden", "min-h-14", "resize-none");
    } finally {
      for (const name of Object.keys(layout)) {
        Reflect.deleteProperty(HTMLTextAreaElement.prototype, name);
      }
    }
  });

  it("enables Concluir only after the person says they saved the key", async () => {
    const user = userEvent.setup();
    const onDone = vi.fn();
    render(<Harness onDone={onDone} />);

    expect(done()).toBeDisabled();
    await user.click(saved());
    expect(done()).toBeEnabled();
    await user.click(saved());
    expect(done()).toBeDisabled();
    await user.click(screen.getByText("Guardei a chave em um lugar seguro"));
    await user.click(done());

    expect(onDone).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(screen.queryByDisplayValue(SCALE_KEY_SECRET)).not.toBeInTheDocument();
  });

  it("never closes with Esc or a click outside", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
    fireEvent.pointerDown(document.body);
    expect(screen.getByRole("dialog", { name: "Chave criada" })).toBeInTheDocument();
  });

  it("copies the key, names the button Chave copiada for 3 seconds, and says so politely", async () => {
    userEvent.setup();
    render(<Harness />);
    const write = vi.spyOn(navigator.clipboard, "writeText");

    vi.useFakeTimers();
    try {
      await act(async () => {
        fireEvent.click(copyButton());
      });

      expect(write).toHaveBeenCalledWith(SCALE_KEY_SECRET);
      expect(copiedButton()).toHaveTextContent("Chave copiada");
      expect(copiedButton()).toHaveFocus();
      expect(screen.queryByRole("button", { name: "Copiar chave" })).not.toBeInTheDocument();
      expect(screen.getByText("Chave copiada para a área de transferência.")).toHaveAttribute(
        "aria-live",
        "polite",
      );
      act(() => vi.advanceTimersByTime(2_999));
      expect(copiedButton()).toBeInTheDocument();
      act(() => vi.advanceTimersByTime(1));
      expect(copyButton()).toHaveTextContent("Copiar chave");
      expect(screen.queryByRole("button", { name: "Chave copiada" })).not.toBeInTheDocument();
    } finally {
      vi.useRealTimers();
    }
  });

  it("tells the person to copy by hand when the browser blocks the copy", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new Error("blocked"));

    await user.click(copyButton());

    expect(
      await screen.findByText("Não foi possível copiar. Selecione a chave e copie."),
    ).toBeInTheDocument();
    expect(copyButton()).toHaveTextContent("Copiar chave");
    expect(screen.getByRole("textbox", { name: "Chave de integração" })).toHaveValue(
      SCALE_KEY_SECRET,
    );
    expect(screen.queryByText("Chave copiada para a área de transferência.")).not.toBeInTheDocument();
  });

  it("asks the browser to warn before leaving while the key is shown", async () => {
    const user = userEvent.setup();
    render(<Harness />);

    const whileOpen = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(whileOpen);
    expect(whileOpen.defaultPrevented).toBe(true);

    await user.click(saved());
    await user.click(done());
    const afterClose = new Event("beforeunload", { cancelable: true });
    window.dispatchEvent(afterClose);
    expect(afterClose.defaultPrevented).toBe(false);
  });
});
