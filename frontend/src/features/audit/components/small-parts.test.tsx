import { render, screen } from "@testing-library/react";
import { describe, expect, it } from "vitest";

import { ActorName, actorText } from "./actor-name";
import { FieldName, FieldValue } from "./field-value";
import { RequestStatusBadge, durationText } from "./request-parts";

describe("audit small parts", () => {
  it("says who did it for each kind of actor", () => {
    expect(actorText({ actor_kind: "user", actor_id: "u1", actor_name: "Ana Souza" })).toBe("Ana Souza");
    expect(actorText({ actor_kind: "user", actor_id: "u1", actor_name: null })).toBe("Conta removida");
    expect(actorText({ actor_kind: "integration", actor_id: "k1", actor_name: "Balança" })).toBe("Balança");
    expect(actorText({ actor_kind: "integration", actor_id: "k1", actor_name: null })).toBe(
      "Chave de integração",
    );
    expect(actorText({ actor_kind: "system", actor_id: null, actor_name: null })).toBe("Sistema");
    expect(actorText({ actor_kind: "anonymous", actor_id: null, actor_name: null })).toBe("Sem login");
  });

  it("marks the viewer's own actions, and only for a person", () => {
    const { rerender } = render(
      <ActorName actor={{ actor_kind: "user", actor_id: "me", actor_name: "Lauro" }} meId="me" />,
    );
    expect(screen.getByText("Você")).toBeInTheDocument();
    rerender(<ActorName actor={{ actor_kind: "integration", actor_id: "me", actor_name: "Chave" }} meId="me" />);
    expect(screen.queryByText("Você")).toBeNull();
  });

  it("writes field names with unknown keys muted, and values by kind", () => {
    render(
      <ul>
        <li data-testid="name">
          <FieldName path={["address", "landmark"]} />
        </li>
        <li data-testid="money">
          <FieldValue path={["cost"]} value={123456} />
        </li>
        <li data-testid="when">
          <FieldValue path={["occurred_at"]} value="2026-10-14T17:30:07Z" />
        </li>
        <li data-testid="date">
          <FieldValue path={["starts_on"]} value="2026-10-01" />
        </li>
        <li data-testid="empty">
          <FieldValue path={["phone"]} value={null} />
        </li>
      </ul>,
    );
    expect(screen.getByTestId("name")).toHaveTextContent("Endereço · landmark");
    expect(screen.getByText("landmark")).toHaveClass("text-muted-foreground");
    expect(screen.getByTestId("money")).toHaveTextContent("R$ 1.234,56");
    expect(screen.getByTestId("when")).toHaveTextContent("14/10/2026 14:30:07");
    expect(screen.getByTestId("date")).toHaveTextContent("01/10/2026");
    expect(screen.getByTestId("empty")).toHaveTextContent("—não informado");
  });

  it("shows a result as a word, a number, and an icon", () => {
    render(<RequestStatusBadge status={404} />);
    const badge = screen.getByText("Recusada 404");
    expect(badge).toHaveAttribute("data-variant", "warning");
    expect(badge.querySelector("svg")).not.toBeNull();
    expect(durationText(42)).toBe("42 ms");
  });
});
