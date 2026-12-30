import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { giveUpAndPress, neverFinishLeaving } from "@/test/leaving-layers";

import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from "./select";

describe("SelectTrigger", () => {
  it("keeps the dark tint on hover, so the placeholder keeps 4.5:1, and shows the hover on the border", () => {
    render(
      <Select>
        <SelectTrigger aria-label="Tipo">
          <SelectValue placeholder="Escolha o tipo" />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="customer">Cliente</SelectItem>
        </SelectContent>
      </Select>,
    );

    const trigger = screen.getByRole("combobox", { name: "Tipo" });
    expect(trigger).toHaveClass("dark:bg-input/30", "dark:hover:border-muted-foreground");
    expect(trigger.className).not.toMatch(/dark:hover:bg-/);
  });
});

describe("SelectContent", () => {
  it("lets go of the focused item when a finger moves the list, and keeps the keyboard in it", () => {
    render(
      <Select defaultOpen defaultValue="supplier">
        <SelectTrigger aria-label="Tipo">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="customer">Cliente</SelectItem>
          <SelectItem value="supplier">Fornecedor</SelectItem>
        </SelectContent>
      </Select>,
    );

    const item = screen.getByRole("option", { name: "Fornecedor" });
    act(() => item.focus());
    fireEvent.touchMove(item, { changedTouches: [{ clientX: 0, clientY: 0 }] });
    expect(screen.getByRole("listbox")).toHaveFocus();
  });

  it.each(["{Enter}", " "])("keeps the value with %j while the list is still leaving after Esc", async (key) => {
    neverFinishLeaving();
    const onValueChange = vi.fn();
    render(
      <Select defaultOpen defaultValue="supplier" onValueChange={onValueChange}>
        <SelectTrigger aria-label="Tipo">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value="customer">Cliente</SelectItem>
          <SelectItem value="supplier">Fornecedor</SelectItem>
        </SelectContent>
      </Select>,
    );
    const item = screen.getByRole("option", { name: "Cliente" });
    act(() => item.focus());

    await giveUpAndPress(item, key);

    expect(onValueChange).not.toHaveBeenCalled();
  });

  function AccountAndAmount() {
    return (
      <>
        <Select>
          <SelectTrigger aria-label="Conta">
            <SelectValue placeholder="Escolha a conta" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="bank">Banco</SelectItem>
            <SelectItem value="cash">Caixa</SelectItem>
          </SelectContent>
        </Select>
        <input aria-label="Valor" />
      </>
    );
  }

  it("leaves the focus in the field the person went to while the list closed", async () => {
    render(<AccountAndAmount />);
    await userEvent.click(screen.getByRole("combobox", { name: "Conta" }));
    fireEvent.keyDown(screen.getByRole("option", { name: "Caixa" }), { key: "Enter" });
    act(() => screen.getByRole("textbox", { name: "Valor" }).focus());
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));

    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Valor" })).toHaveFocus();
    expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Caixa");
  });

  it("returns the focus to the trigger after choosing and after Esc", async () => {
    render(<AccountAndAmount />);
    const trigger = screen.getByRole("combobox", { name: "Conta" });
    await userEvent.click(trigger);
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(trigger).toHaveFocus());

    await userEvent.click(trigger);
    await userEvent.click(screen.getByRole("option", { name: "Banco" }));
    await waitFor(() => expect(trigger).toHaveFocus());
    expect(trigger).toHaveTextContent("Banco");
  });
});

describe("a touch outside an open Select", () => {
  function AccountAndPay({ onPay }: { onPay: () => void }) {
    return (
      <>
        <Select defaultOpen defaultValue="bank">
          <SelectTrigger aria-label="Conta">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="bank">Banco</SelectItem>
          </SelectContent>
        </Select>
        <button type="button" onClick={onPay}>
          Pagar
        </button>
      </>
    );
  }
  const settle = () => act(() => new Promise((resolve) => setTimeout(resolve, 20)));

  it("spends the touch that closes it, and leaves the next one alone", async () => {
    render(<AccountAndPay onPay={vi.fn()} />);
    await settle();
    fireEvent.pointerDown(document.documentElement, { pointerType: "touch" });
    expect(screen.queryByRole("listbox")).not.toBeInTheDocument();
    expect(fireEvent.touchEnd(document.documentElement, { touches: [] })).toBe(false);

    const pay = screen.getByRole("button", { name: "Pagar" });
    fireEvent.pointerDown(pay, { pointerType: "touch", isPrimary: true });
    expect(fireEvent.touchEnd(pay, { touches: [] })).toBe(true);
  });

  it("spends the click of a pen that sends no touch events, never one made by the keyboard", async () => {
    const onPay = vi.fn();
    render(<AccountAndPay onPay={onPay} />);
    await settle();
    fireEvent.pointerDown(document.documentElement, { pointerType: "pen" });
    const pay = screen.getByRole("button", { name: "Pagar" });
    fireEvent.click(pay, { detail: 0 });
    expect(onPay).toHaveBeenCalledTimes(1);
    fireEvent.click(pay, { detail: 1 });
    expect(onPay).toHaveBeenCalledTimes(1);
    fireEvent.click(pay, { detail: 1 });
    expect(onPay).toHaveBeenCalledTimes(2);
  });

  it("does nothing to a mouse", async () => {
    render(<AccountAndPay onPay={vi.fn()} />);
    await settle();
    fireEvent.pointerDown(document.documentElement, { pointerType: "mouse" });
    expect(fireEvent.click(document.documentElement, { detail: 1 })).toBe(true);
  });
});

describe("a closed Select", () => {
  const onKeyDown = vi.fn();
  function Accounts({ options }: { options: string[] }) {
    return (
      <Select defaultValue={options[0]}>
        <SelectTrigger aria-label="Conta" onKeyDown={onKeyDown}>
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {options.map((option) => (
            <SelectItem key={option} value={option}>
              {option}
            </SelectItem>
          ))}
        </SelectContent>
      </Select>
    );
  }

  it.each([
    ["an account", ["341 Itaú", "237 Bradesco"]],
    ["an installment", ["1 · vence 30/06/2026", "2 · vence 30/07/2026"]],
  ])("keeps the choice when a digit is typed on it (%s)", async (_name, options) => {
    onKeyDown.mockClear();
    render(<Accounts options={options} />);
    const trigger = screen.getByRole("combobox", { name: "Conta" });
    act(() => trigger.focus());
    await userEvent.keyboard("2");
    await userEvent.keyboard("[Numpad2]");

    expect(trigger).toHaveTextContent(options[0]);
    expect(trigger).toHaveAttribute("aria-expanded", "false");
    expect(onKeyDown).toHaveBeenCalled();
  });

  it("leaves a digit with a modifier to the browser", () => {
    render(<Accounts options={["341 Itaú", "237 Bradesco"]} />);
    const trigger = screen.getByRole("combobox", { name: "Conta" });
    expect(fireEvent.keyDown(trigger, { key: "2", ctrlKey: true })).toBe(true);
    expect(fireEvent.keyDown(trigger, { key: "2" })).toBe(false);
  });

  it("still changes the choice with a letter", async () => {
    render(<Accounts options={["Itaú", "Bradesco"]} />);
    const trigger = screen.getByRole("combobox", { name: "Conta" });
    act(() => trigger.focus());
    await userEvent.keyboard("b");
    expect(trigger).toHaveTextContent("Bradesco");
  });

  it.each(["{Enter}", " ", "{ArrowDown}"])("still opens with %j, and a digit finds the option in the open list", async (key) => {
    render(<Accounts options={["341 Itaú", "237 Bradesco"]} />);
    const trigger = screen.getByRole("combobox", { name: "Conta" });
    act(() => trigger.focus());
    await userEvent.keyboard(key);
    expect(await screen.findByRole("listbox")).toBeInTheDocument();
    await userEvent.keyboard("2");
    await waitFor(() => expect(screen.getByRole("option", { name: "237 Bradesco" })).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    expect(trigger).toHaveTextContent("237 Bradesco");
  });
});
