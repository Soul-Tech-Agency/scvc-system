import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { AttentionButton, AttentionStrip } from "./attention-strip";

describe("AttentionStrip", () => {
  it("is a polite status with a heading and one line per case, each with its buttons", async () => {
    const show = vi.fn();
    render(
      <AttentionStrip
        title="Tickets que precisam de você"
        lines={[
          {
            id: "awaiting",
            text: "12 tickets aguardam vínculo e ainda não entraram no estoque.",
            actions: (
              <>
                <AttentionButton onClick={show}>Ver tickets</AttentionButton>
                <AttentionButton>Vincular códigos</AttentionButton>
              </>
            ),
          },
          {
            id: "rejected",
            text: "1 ticket foi recusado pelo estoque.",
            actions: <AttentionButton>Ver tickets</AttentionButton>,
          },
        ]}
      />,
    );

    const strip = screen.getByRole("status");
    expect(within(strip).getByRole("heading", { level: 2, name: "Tickets que precisam de você" })).toBeInTheDocument();
    const lines = within(strip).getAllByRole("listitem");
    expect(lines).toHaveLength(2);
    expect(lines[0]).toHaveTextContent("12 tickets aguardam vínculo e ainda não entraram no estoque.");
    expect(within(lines[1]).getByRole("button", { name: "Ver tickets" })).toBeInTheDocument();

    await userEvent.click(within(lines[0]).getByRole("button", { name: "Ver tickets" }));
    expect(show).toHaveBeenCalledOnce();
  });

  it("leaves no empty space for a line without actions", () => {
    render(<AttentionStrip title="Tarefas que precisam de você" lines={[{ id: "new", text: "1 tarefa nova para você", actions: null }]} />);

    expect(screen.getByRole("listitem").children).toHaveLength(1);
  });

  it("is not drawn when no case needs a person", () => {
    const { container } = render(<AttentionStrip title="Compras que precisam de você" lines={[]} />);

    expect(container).toBeEmptyDOMElement();
  });
});
