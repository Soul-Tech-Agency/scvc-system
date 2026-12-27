import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useForm } from "react-hook-form";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { giveUpAndPress, neverFinishLeaving } from "@/test/leaving-layers";
import { setViewportWidth } from "@/test/match-media";
import { resetNavigation } from "@/test/navigation";

import { blankRow, type QualityRowInput } from "../schemas/quality-items-schema";
import { renderPage } from "../test/helpers";
import { QualityItemsField } from "./quality-items-field";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const MOISTURE = blankRow({ name: "Umidade", value: "14,00" });
const INSECTS = blankRow({ name: "Insetos vivos", kind: "yes_no", allowed: "no" });
const KIND = blankRow({ name: "Tipo de produto", kind: "text", text: "Declarado Intacta" });

function Harness({ items }: { items: QualityRowInput[] }) {
  const form = useForm<{ items: QualityRowInput[] }>({ defaultValues: { items } });
  return (
    <main>
      <h1>Contrato</h1>
      <QualityItemsField form={form} name="items" legend="Padrão de classificação" />
    </main>
  );
}

describe("QualityItemsField: accessibility and keyboard", () => {
  beforeEach(() => {
    resetNavigation();
    setViewportWidth(1280);
  });

  it("has no serious axe violation with every kind of limit, and the laudo list marks the items already there", async () => {
    renderPage(<Harness items={[MOISTURE, INSECTS, KIND]} />);
    await screen.findByRole("textbox", { name: "Nome do item 3" });
    expect(await seriousAxeViolations()).toEqual([]);

    await userEvent.click(screen.getByRole("button", { name: "Adicionar do laudo" }));
    expect(await screen.findByRole("button", { name: "Adicionar 0 itens" })).toBeDisabled();
    expect(screen.getByRole("option", { name: /Umidade/ })).toHaveAttribute("aria-disabled", "true");
    expect(screen.getAllByText("Já está no padrão")).toHaveLength(3);
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("has no serious axe violation in the laudo sheet on a phone", async () => {
    setViewportWidth(360);
    renderPage(<Harness items={[]} />);
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar do laudo" }));
    await screen.findByRole("dialog", { name: "Adicionar do laudo" });
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
  });

  it("ticks nothing in the laudo list while it is still leaving after Esc", async () => {
    neverFinishLeaving();
    renderPage(<Harness items={[]} />);
    await userEvent.click(await screen.findByRole("button", { name: "Adicionar do laudo" }));
    await userEvent.keyboard("{ArrowDown}{Enter}");
    expect(screen.getByRole("button", { name: "Adicionar 1 item" })).toBeEnabled();

    await giveUpAndPress(screen.getByRole("combobox", { name: "Buscar item do laudo" }), "{Enter}");

    expect(screen.getByRole("button", { name: "Adicionar 0 itens" })).toBeDisabled();
  });

  it("clears the limit when its kind changes, and says so", async () => {
    renderPage(<Harness items={[MOISTURE]} />);
    const pick = async (option: string) => {
      await userEvent.click(await screen.findByRole("combobox", { name: "Tipo de limite do item 1" }));
      await userEvent.click(await screen.findByRole("option", { name: option }));
    };
    await pick("Texto");
    expect(await screen.findByText("Limite limpo: o tipo mudou.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Texto do item 1" })).toHaveValue("");
    await pick("Máximo");
    expect(screen.getByRole("textbox", { name: "Limite do item 1" })).toHaveValue("");
    expect(screen.getByRole("combobox", { name: "Unidade do item 1" })).toHaveTextContent("%");
  });

  it("stops at 50 items and says so, also for the laudo", async () => {
    renderPage(
      <Harness items={Array.from({ length: 50 }, (_, index) => blankRow({ name: `Item ${index + 1}`, value: "1,00" }))} />,
    );
    await screen.findByRole("textbox", { name: "Nome do item 50" });
    expect(screen.getByRole("button", { name: "Adicionar item" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Adicionar do laudo" })).toBeDisabled();
    expect(screen.getByText("No máximo 50 itens.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover o item 50" }));
    expect(screen.getByRole("button", { name: "Adicionar item" })).toBeEnabled();
    expect(screen.getByRole("button", { name: "Adicionar do laudo" })).toBeEnabled();
    expect(screen.queryByText("No máximo 50 itens.")).not.toBeInTheDocument();
  });

  it("reorders and removes items with the keyboard alone, with the focus following the item", async () => {
    renderPage(<Harness items={[MOISTURE, INSECTS]} />);
    const down = await screen.findByRole("button", { name: "Descer o item 1" });
    expect(screen.getByRole("button", { name: "Subir o item 1" })).toBeDisabled();
    down.focus();
    await userEvent.keyboard("{Enter}");
    expect(await screen.findByText("Item 1 movido para a posição 2 de 2.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome do item 1" })).toHaveValue("Insetos vivos");
    expect(screen.getByRole("textbox", { name: "Nome do item 2" })).toHaveValue("Umidade");
    await waitFor(() => expect(screen.getByRole("button", { name: "Subir o item 2" })).toHaveFocus());

    screen.getByRole("button", { name: "Remover o item 1" }).focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome do item 1" })).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Nome do item 1" })).toHaveValue("Umidade");

    screen.getByRole("button", { name: "Remover o item 1" }).focus();
    await userEvent.keyboard("{Enter}");
    await waitFor(() => expect(screen.getByRole("button", { name: "Adicionar item" })).toHaveFocus());
  });
});
