import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import Link from "next/link";
import { describe, expect, it, vi } from "vitest";

import { FocusedAlert, FocusedAlertAction } from "./focused-alert";

describe("FocusedAlert", () => {
  it("announces the message and takes the focus when it appears", () => {
    render(
      <>
        <button type="button">Salvar</button>
        <FocusedAlert message="Outra pessoa alterou este parceiro." />
      </>,
    );

    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("Outra pessoa alterou este parceiro.");
    expect(alert).toHaveFocus();
    expect(alert).toHaveAttribute("tabindex", "-1");
  });

  it("takes the focus again when the message changes", () => {
    const { rerender } = render(
      <>
        <button type="button">Salvar</button>
        <FocusedAlert message="Primeiro problema." />
      </>,
    );
    screen.getByRole("button", { name: "Salvar" }).focus();

    rerender(
      <>
        <button type="button">Salvar</button>
        <FocusedAlert message="Segundo problema." />
      </>,
    );

    expect(screen.getByRole("alert")).toHaveFocus();
  });

  it("shows the hint and the action the screen gives", async () => {
    const onClick = vi.fn();
    render(
      <FocusedAlert
        message="Esta chave foi alterada."
        hint="Confira os dados antes de salvar."
        action={<FocusedAlertAction onClick={onClick}>Atualizar</FocusedAlertAction>}
      />,
    );

    expect(screen.getByText("Confira os dados antes de salvar.")).toBeInTheDocument();
    const action = screen.getByRole("button", { name: "Atualizar" });
    expect(action).toHaveAttribute("type", "button");
    expect(action).toHaveAttribute("data-variant", "outline");
    await userEvent.click(action);
    expect(onClick).toHaveBeenCalledTimes(1);
  });

  it("renders the action as a link when asked, without a button type", () => {
    render(
      <FocusedAlert
        message="Esta chave não existe mais."
        action={
          <FocusedAlertAction asChild>
            <Link href="/chaves-de-integracao">Voltar para as chaves</Link>
          </FocusedAlertAction>
        }
      />,
    );

    const link = screen.getByRole("link", { name: "Voltar para as chaves" });
    expect(link).toHaveAttribute("href", "/chaves-de-integracao");
    expect(link).not.toHaveAttribute("type");
  });

  it("shows only the message when nothing else is given", () => {
    render(<FocusedAlert message="Não foi possível salvar." />);

    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.getByRole("alert").querySelectorAll("p")).toHaveLength(1);
  });
});
