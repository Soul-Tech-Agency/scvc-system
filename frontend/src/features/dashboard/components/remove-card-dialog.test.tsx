import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import type { Formula, LayoutCard } from "../api/types";
import { aCard, cardId } from "../test/dashboard-factories";
import { RemoveCardDialog } from "./remove-card-dialog";

const use = (position: number): Formula => ({ card: cardId(position) });

function open(cards: LayoutCard[]) {
  const onConfirm = vi.fn();
  render(<RemoveCardDialog open onOpenChange={() => {}} card={cards[0]} cards={cards} onConfirm={onConfirm} />);
  return { onConfirm, dialog: screen.getByRole("alertdialog") };
}

describe("RemoveCardDialog", () => {
  it("names the one that uses the card and what happens to it (AC-107)", async () => {
    const { dialog, onConfirm } = open([aCard(1, { title: "Caixa" }), aCard(2, { title: "Metade", formula: use(1) })]);
    expect(dialog).toHaveAccessibleName("Remover o card Caixa?");
    expect(dialog).toHaveAccessibleDescription(
      "Ele sai do seu dashboard. 1 card usa este na fórmula e vai parar de mostrar o valor: Metade. Esta ação não pode ser desfeita.",
    );
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    expect(onConfirm).toHaveBeenCalledOnce();
  });

  it("counts those that use it through others, and tells the same titles apart", () => {
    const { dialog } = open([
      aCard(1, { title: "Caixa" }),
      aCard(2, { title: "Metade", formula: use(1) }),
      aCard(3, { title: "Metade", formula: use(2) }),
    ]);
    expect(dialog).toHaveAccessibleDescription(
      /2 cards usam este na fórmula e vão parar de mostrar o valor: Metade \(posição 2\) e Metade \(posição 3\)\./,
    );
  });

  it("keeps the usual text when nothing uses the card", () => {
    expect(open([aCard(1), aCard(2)]).dialog).toHaveAccessibleDescription(/^Ele sai do seu dashboard\. Os outros cards e os avisos não mudam\./);
  });
});
