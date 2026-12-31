import { zodResolver } from "@hookform/resolvers/zod";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { describe, expect, it, vi } from "vitest";

import { Form } from "@/components/shared/form";
import { seriousAxeViolations } from "@/test/axe";

import { emptyRoutine, routineSchema, type RoutineInput, type RoutineValues } from "../schemas/routine-schema";
import { ChecklistItemsField } from "./checklist-items-field";

vi.setConfig({ testTimeout: 30_000 });

const saved = vi.fn<(items: RoutineValues["items"]) => void>();

function Harness({ items }: { items: string[] }) {
  const form = useForm<RoutineInput, unknown, RoutineValues>({
    resolver: zodResolver(routineSchema()),
    defaultValues: {
      ...emptyRoutine("2026-10-17", { area_id: "a1", responsibles: [{ kind: "member", id: "u1" }] }),
      title: "Tratar as galinhas",
      items: items.map((text) => ({ item_id: `id-${text}`, text })),
    },
  });
  return (
    <Form form={form} onSubmit={(values) => saved(values.items)}>
      <ChecklistItemsField form={form} />
      <button type="submit">Salvar</button>
    </Form>
  );
}

const button = (name: string) => screen.getByRole("button", { name });
const item = (number: number) => screen.getByRole<HTMLInputElement>("textbox", { name: `Item ${number}` });
const rows = () => screen.queryAllByRole<HTMLInputElement>("textbox").map((input) => input.value);

describe("ChecklistItemsField", () => {
  it("adds an item at the end and goes to it", async () => {
    render(<Harness items={["Ração"]} />);
    expect(screen.getByText("1 de 30 itens")).toBeInTheDocument();

    await userEvent.click(button("Adicionar item"));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Item 2" })).toHaveFocus());
    await userEvent.keyboard("Água");

    expect(rows()).toEqual(["Ração", "Água"]);
    expect(screen.getByText("2 de 30 itens")).toBeInTheDocument();
    expect(await seriousAxeViolations()).toEqual([]);
  });

  it("moves an item with its id, says where it is, and keeps the focus on a button that still works", async () => {
    render(<Harness items={["Ração", "Água", "Ovos"]} />);
    expect(button("Subir o item 1")).toBeDisabled();
    expect(button("Descer o item 3")).toBeDisabled();

    await userEvent.click(button("Subir o item 3"));
    expect(rows()).toEqual(["Ração", "Ovos", "Água"]);
    expect(screen.getByText("Item 3 movido para a posição 2 de 3.")).toBeInTheDocument();
    await waitFor(() => expect(button("Subir o item 2")).toHaveFocus());

    await userEvent.keyboard("{Enter}");
    expect(rows()).toEqual(["Ovos", "Ração", "Água"]);
    await waitFor(() => expect(button("Descer o item 1")).toHaveFocus());

    await userEvent.click(button("Salvar"));
    await waitFor(() =>
      expect(saved).toHaveBeenLastCalledWith([
        { item_id: "id-Ovos", text: "Ovos" },
        { item_id: "id-Ração", text: "Ração" },
        { item_id: "id-Água", text: "Água" },
      ]),
    );
  });

  it("removes an item and goes to the one that took its place, or to Adicionar item", async () => {
    render(<Harness items={["Ração", "Água"]} />);

    await userEvent.click(button("Remover o item 1"));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Item 1" })).toHaveFocus());
    expect(rows()).toEqual(["Água"]);

    await userEvent.click(button("Remover o item 1"));
    await waitFor(() => expect(button("Adicionar item")).toHaveFocus());
    expect(rows()).toEqual([]);
  });

  it("makes one item of each pasted line", async () => {
    render(<Harness items={["Ração"]} />);
    await userEvent.click(button("Adicionar item"));
    await userEvent.click(screen.getByRole("textbox", { name: "Item 2" }));
    await userEvent.paste("Água\n\n  Ovos \r\nCama");
    expect(rows()).toEqual(["Ração", "Água", "Ovos", "Cama"]);

    await userEvent.click(screen.getByRole("textbox", { name: "Item 1" }));
    await userEvent.paste("Milho\nSal");
    expect(rows()).toEqual(["Ração", "Milho", "Sal", "Água", "Ovos", "Cama"]);
  });

  it("puts the pasted lines in the place of a text that is wholly selected", async () => {
    render(<Harness items={["Ração", "Água"]} />);
    await userEvent.click(item(1));
    item(1).select();
    await userEvent.paste("Milho\nSal");
    expect(rows()).toEqual(["Milho", "Sal", "Água"]);
  });

  it("goes to the next item with Enter, opens one after the last, and stays on a last one that is empty", async () => {
    render(<Harness items={["Ração", "Água"]} />);
    saved.mockClear();
    expect(item(1)).toHaveAttribute("enterkeyhint", "next");

    await userEvent.click(item(1));
    await userEvent.keyboard("{Enter}");
    expect(item(2)).toHaveFocus();
    expect(rows()).toEqual(["Ração", "Água"]);

    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(item(3)).toHaveFocus());
    await userEvent.keyboard("{Enter}");
    expect(item(3)).toHaveFocus();
    expect(rows()).toEqual(["Ração", "Água", ""]);
    expect(saved).not.toHaveBeenCalled();
  });

  it("stays on the last of the 30 items with Enter, and says why", async () => {
    render(<Harness items={Array.from({ length: 30 }, (_, index) => `Item ${index}`)} />);
    saved.mockClear();
    const spoken = screen.getAllByRole("status").at(-1);

    await userEvent.click(item(30));
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(spoken).toHaveTextContent("A lista pode ter no máximo 30 itens."));
    expect(item(30)).toHaveFocus();
    expect(rows()).toHaveLength(30);
    expect(saved).not.toHaveBeenCalled();
  });

  it("stops at 30 items and says what was left out", async () => {
    render(<Harness items={Array.from({ length: 28 }, (_, index) => `Item ${index}`)} />);
    await userEvent.click(button("Adicionar item"));
    expect(button("Adicionar item")).toBeEnabled();
    await userEvent.click(screen.getByRole("textbox", { name: "Item 29" }));
    await userEvent.paste("Um\nDois\nTrês");

    expect(rows().slice(-2)).toEqual(["Um", "Dois"]);
    expect(screen.getByText("Só cabem 30 itens. Os que passaram foram ignorados.")).toBeInTheDocument();
    expect(button("Adicionar item")).toBeDisabled();

    await userEvent.click(button("Remover o item 30"));
    await userEvent.click(button("Adicionar item"));
    expect(screen.getByText("A lista pode ter no máximo 30 itens.")).toBeInTheDocument();
    expect(button("Adicionar item")).toHaveAccessibleDescription("A lista pode ter no máximo 30 itens.");
  });

  it("has the place of the notice of 30 items before there is something to say, so it is read aloud", async () => {
    render(<Harness items={Array.from({ length: 29 }, (_, index) => `Item ${index}`)} />);
    const statuses = screen.getAllByRole("status");
    const texts = () => statuses.map((status) => status.textContent);
    expect(texts()).toEqual(["29 de 30 itens", "", ""]);

    await userEvent.click(button("Adicionar item"));
    expect(texts()).toEqual(["30 de 30 itens", "A lista pode ter no máximo 30 itens.", ""]);
  });

  it("asks for the text of an empty item, on it", async () => {
    render(<Harness items={["Ração", "", "Ovos"]} />);
    saved.mockClear();
    await userEvent.click(button("Salvar"));
    const empty = screen.getByRole("textbox", { name: "Item 2" });
    await waitFor(() => expect(empty).toHaveAccessibleDescription(expect.stringContaining("Informe o item.")));
    expect(empty).toBeInvalid();
    expect(empty).toHaveFocus();
    expect(saved).not.toHaveBeenCalled();
  });
});
