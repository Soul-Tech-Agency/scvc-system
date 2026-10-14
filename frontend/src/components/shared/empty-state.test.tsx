import { render, screen } from "@testing-library/react";
import { Handshake } from "lucide-react";
import { describe, expect, it } from "vitest";

import { EmptyState } from "./empty-state";

describe("EmptyState", () => {
  it("renders the title, the sentence, and the action", () => {
    render(
      <EmptyState
        icon={Handshake}
        title="Nenhum parceiro cadastrado"
        description="Cadastre clientes, produtores e transportadoras."
        action={<button type="button">Cadastrar parceiro</button>}
      />,
    );

    expect(
      screen.getByRole("heading", { level: 2, name: "Nenhum parceiro cadastrado" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Cadastre clientes, produtores e transportadoras."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Cadastrar parceiro" }),
    ).toBeInTheDocument();
  });

  it("has no button when no action is given", () => {
    render(
      <EmptyState
        icon={Handshake}
        title="Nenhum parceiro cadastrado"
        description="Cadastre clientes, produtores e transportadoras."
        headingLevel={3}
      />,
    );

    expect(screen.getByRole("heading", { level: 3 })).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
  });
});
