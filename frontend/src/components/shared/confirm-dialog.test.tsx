import { fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { DropdownMenu } from "radix-ui";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { ApiError } from "@/lib/api/api-error";
import { notify } from "@/lib/notify";

import { ConfirmDialog, type ConfirmDialogProps } from "./confirm-dialog";

function Harness(props: Partial<ConfirmDialogProps> & Pick<ConfirmDialogProps, "onConfirm">) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Remover João
      </button>
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        title="Remover o parceiro João da Silva?"
        description="Ele sai da lista de parceiros. Esta ação não pode ser desfeita."
        confirmLabel="Remover"
        pendingLabel="Removendo…"
        {...props}
      />
    </>
  );
}

describe("ConfirmDialog, simple", () => {
  it("states the consequence, names the buttons by the action, and starts on Cancelar", async () => {
    render(<Harness onConfirm={vi.fn()} />);

    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    const dialog = screen.getByRole("alertdialog", { name: "Remover o parceiro João da Silva?" });
    expect(dialog).toHaveAccessibleDescription(
      "Ele sai da lista de parceiros. Esta ação não pode ser desfeita.",
    );
    expect(screen.getByRole("button", { name: "Cancelar" })).toHaveFocus();
    expect(screen.getByRole("button", { name: "Remover" })).toBeInTheDocument();
  });

  it("shows the pending label, disables both buttons, and closes on success", async () => {
    let finish: () => void = () => undefined;
    const onConfirm = vi.fn(
      () => new Promise<void>((resolve) => {
        finish = resolve;
      }),
    );
    render(<Harness onConfirm={onConfirm} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    await userEvent.click(screen.getByRole("button", { name: "Remover" }));

    expect(screen.getByRole("button", { name: "Removendo…" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();

    finish();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Remover João" })).toHaveFocus();
  });

  it("stays open with the API's message in an alert for a code the screen names", async () => {
    const onConfirm = vi.fn().mockRejectedValue(
      new ApiError({ status: 409, code: "partner_in_use", message: "O parceiro tem movimentos." }),
    );
    render(<Harness onConfirm={onConfirm} codes={["partner_in_use"]} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    await userEvent.click(screen.getByRole("button", { name: "Remover" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("O parceiro tem movimentos.");
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover" })).toBeEnabled();
  });

  it("uses Voltar as the dismiss when the action is a Cancelar of the business", async () => {
    render(
      <Harness
        onConfirm={vi.fn()}
        title="Cancelar a venda?"
        confirmLabel="Cancelar venda"
        cancelLabel="Voltar"
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    await userEvent.click(screen.getByRole("button", { name: "Voltar" }));

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });
});

describe("ConfirmDialog, strong", () => {
  it("keeps the confirm disabled until the text matches, ignoring case and spaces", async () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} confirmText="Cerealista Boa Safra" />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    const confirm = screen.getByRole("button", { name: "Remover" });
    const field = screen.getByRole("textbox", {
      name: "Para confirmar, digite Cerealista Boa Safra",
    });
    expect(confirm).toBeDisabled();

    await userEvent.type(field, "cerealista boa");
    expect(confirm).toBeDisabled();
    await userEvent.type(field, " SAFRA ");
    expect(confirm).toBeEnabled();

    await userEvent.click(confirm);
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("asks for the accents by default", async () => {
    render(<Harness onConfirm={vi.fn()} confirmText="PRODUÇÃO" />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    await userEvent.type(screen.getByRole("textbox"), "producao");

    expect(screen.getByRole("button", { name: "Remover" })).toBeDisabled();
  });

  it("matches the text without its accents when the screen asks for it", async () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} confirmText="PRODUÇÃO" ignoreAccents />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    const field = screen.getByRole("textbox", { name: "Para confirmar, digite PRODUÇÃO" });

    await userEvent.type(field, "produca");
    expect(screen.getByRole("button", { name: "Remover" })).toBeDisabled();
    await userEvent.type(field, "o");
    expect(screen.getByRole("button", { name: "Remover" })).toBeEnabled();
    await userEvent.clear(field);
    await userEvent.type(field, " Produção ");
    expect(screen.getByRole("button", { name: "Remover" })).toBeEnabled();

    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("starts empty every time it opens", async () => {
    render(<Harness onConfirm={vi.fn()} confirmText="APAGAR" />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    await userEvent.type(screen.getByRole("textbox"), "APAGAR");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    expect(screen.getByRole("textbox")).toHaveValue("");
  });
});

describe("ConfirmDialog, errors (docs/design-system.md 6.5 and 9)", () => {
  async function confirmWith(error: unknown, codes?: readonly string[]) {
    render(<Harness onConfirm={vi.fn().mockRejectedValue(error)} codes={codes} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Remover" })).toBeEnabled());
  }

  it("stays open and enables both buttons again after any error", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    await confirmWith(new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." }));

    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancelar" })).toBeEnabled();
  });

  it("shows the network failure in a toast over the dialog", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);

    await confirmWith(
      new ApiError({
        status: 0,
        code: "network",
        message: "Sem conexão com o servidor. Confira a internet e tente de novo.",
      }),
    );

    expect(toast).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo.");
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("shows the internal error text for a failure that is not from the API", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);

    await confirmWith(new TypeError("boom"));

    expect(toast).toHaveBeenCalledWith("Erro interno. Tente novamente.");
  });

  it("keeps a network failure's message on the dialog when the screen names the network code", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);

    await confirmWith(
      new ApiError({
        status: 0,
        code: "network",
        message: "Sem conexão com o servidor. Confira a internet e tente de novo.",
      }),
      ["network"],
    );

    expect(screen.getByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(toast).not.toHaveBeenCalled();
  });

  it("keeps the keyboard on the confirm button after a failure", async () => {
    vi.spyOn(notify, "error").mockImplementation(() => 1);

    await confirmWith(new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." }));

    expect(screen.getByRole("button", { name: "Remover" })).toHaveFocus();
  });

  it("clears the message when the dialog is opened again", async () => {
    await confirmWith(
      new ApiError({ status: 409, code: "partner_in_use", message: "O parceiro tem movimentos." }),
      ["partner_in_use"],
    );
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));

    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows an error the screen's spec does not name as a toast and leaves no alert in the dialog", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);

    await confirmWith(new ApiError({ status: 500, code: "internal", message: "Erro interno. Tente novamente." }));

    expect(toast).toHaveBeenCalledWith("Erro interno. Tente novamente.");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("shows a business-rule code as an alert only when the screen names it", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);

    await confirmWith(new ApiError({ status: 409, code: "category_in_use", message: "A categoria está em uso." }));

    expect(toast).toHaveBeenCalledWith("A categoria está em uso.");
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });
});

describe("ConfirmDialog, keyboard", () => {
  it("confirms the strong variant with Enter in the field only when the text matches", async () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} confirmText="APAGAR" />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    const field = screen.getByRole("textbox");

    await userEvent.type(field, "APAG{Enter}");
    expect(onConfirm).not.toHaveBeenCalled();
    await userEvent.type(field, "AR{Enter}");

    expect(onConfirm).toHaveBeenCalledTimes(1);
  });

  it("never confirms twice when the button is pressed again while it works", async () => {
    let finish: () => void = () => undefined;
    const onConfirm = vi.fn(
      () => new Promise<void>((resolve) => {
        finish = resolve;
      }),
    );
    render(<Harness onConfirm={onConfirm} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    await userEvent.click(screen.getByRole("button", { name: "Removendo…" }));
    await userEvent.keyboard("{Enter}");

    expect(onConfirm).toHaveBeenCalledTimes(1);
    finish();
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
  });

  it("does not close when the person clicks outside of it", async () => {
    render(<Harness onConfirm={vi.fn()} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    const overlay = document.querySelector("[data-slot='alert-dialog-overlay']");
    expect(overlay).not.toBeNull();
    if (overlay) {
      fireEvent.pointerDown(overlay);
      fireEvent.mouseDown(overlay);
      fireEvent.click(overlay);
    }

    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("closes with Esc when nothing is running and returns the focus to the opener", async () => {
    render(<Harness onConfirm={vi.fn()} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    await userEvent.keyboard("{Escape}");

    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover João" })).toHaveFocus();
  });
});

function RowMenu({ removeRow }: { removeRow: boolean }) {
  const [open, setOpen] = useState(false);
  const [removed, setRemoved] = useState(false);
  return (
    <>
      <h1>Parceiros</h1>
      <table aria-label="Lista de parceiros">
        <tbody>
          {removed ? null : (
            <tr>
              <td>João</td>
              <td>
                <DropdownMenu.Root>
                  <DropdownMenu.Trigger aria-label="Ações de João">…</DropdownMenu.Trigger>
                  <DropdownMenu.Portal>
                    <DropdownMenu.Content>
                      <DropdownMenu.Item onSelect={() => setOpen(true)}>Remover</DropdownMenu.Item>
                    </DropdownMenu.Content>
                  </DropdownMenu.Portal>
                </DropdownMenu.Root>
              </td>
            </tr>
          )}
        </tbody>
      </table>
      <ConfirmDialog
        open={open}
        onOpenChange={setOpen}
        title="Remover o parceiro João?"
        description="Ele sai da lista de parceiros."
        confirmLabel="Remover"
        onConfirm={() => {
          if (removeRow) setRemoved(true);
        }}
      />
    </>
  );
}

describe("ConfirmDialog opened from a row menu", () => {
  it("returns the focus to the menu's button", async () => {
    render(<RowMenu removeRow={false} />);
    await userEvent.click(screen.getByRole("button", { name: "Ações de João" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover" }));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();

    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.getByRole("button", { name: "Ações de João" })).toHaveFocus());
  });

  it("puts the focus on the list when the row is gone", async () => {
    render(<RowMenu removeRow />);
    await userEvent.click(screen.getByRole("button", { name: "Ações de João" }));
    await userEvent.click(screen.getByRole("menuitem", { name: "Remover" }));

    await userEvent.click(screen.getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(screen.getByRole("table", { name: "Lista de parceiros" })).toHaveFocus());
  });
});

describe("ConfirmDialog, a rule that blocks the action", () => {
  const lastOwner = new ApiError({
    status: 422,
    code: "last_owner",
    message: "A companhia precisa ter pelo menos um dono.",
  });

  it("shows the API's message and the way out, leaving only Fechar", async () => {
    render(
      <Harness
        onConfirm={() => Promise.reject(lastOwner)}
        blockingCodes={{ last_owner: "Torne outra pessoa dona antes, ou apague a companhia." }}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    await userEvent.click(screen.getByRole("button", { name: "Remover" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("A companhia precisa ter pelo menos um dono.");
    expect(alert).toHaveTextContent("Torne outra pessoa dona antes, ou apague a companhia.");
    expect(screen.queryByRole("button", { name: "Remover" })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Cancelar" })).not.toBeInTheDocument();
    const close = screen.getByRole("button", { name: "Fechar" });
    await waitFor(() => expect(close).toHaveFocus());

    await userEvent.click(close);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("lets the way out read the refusal", async () => {
    render(
      <Harness
        onConfirm={() => Promise.reject(lastOwner)}
        blockingCodes={{ last_owner: (error) => (error === lastOwner ? "Veja quem é dono." : null) }}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Veja quem é dono.");
    expect(screen.queryByRole("button", { name: "Remover" })).not.toBeInTheDocument();
  });

  it("starts fresh when opened again", async () => {
    render(<Harness onConfirm={() => Promise.reject(lastOwner)} blockingCodes={{ last_owner: null }} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    await userEvent.click(await screen.findByRole("button", { name: "Fechar" }));

    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    expect(screen.getByRole("button", { name: "Remover" })).toBeInTheDocument();
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("labels the strong field with the screen's own words", async () => {
    render(
      <Harness
        onConfirm={vi.fn()}
        confirmText="Cerealista Boa Safra"
        confirmTextLabel="Para confirmar, digite o nome da companhia"
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    const field = screen.getByRole("textbox", { name: "Para confirmar, digite o nome da companhia" });
    expect(screen.getByRole("button", { name: "Remover" })).toBeDisabled();
    await userEvent.type(field, "cerealista boa safra ");
    expect(screen.getByRole("button", { name: "Remover" })).toBeEnabled();
  });

  it("leaves company_required to the company picker, without a toast", async () => {
    const error = vi.spyOn(notify, "error");
    render(
      <Harness
        onConfirm={() =>
          Promise.reject(new ApiError({ status: 400, code: "company_required", message: "Escolha." }))
        }
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(screen.getByRole("button", { name: "Remover" })).toBeEnabled());
    expect(error).not.toHaveBeenCalled();
  });
});

describe("ConfirmDialog, extra lines and notices", () => {
  it("adds the screen's line under the API's message for a code it names, and tells the host", async () => {
    const onError = vi.fn();
    const failure = new ApiError({ status: 422, code: "insufficient_stock", message: "Saldo insuficiente." });
    render(
      <Harness
        onConfirm={() => Promise.reject(failure)}
        codes={["insufficient_stock"]}
        codeHints={{ insufficient_stock: "O estoque já não tem a quantidade." }}
        onError={onError}
      />,
    );
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("Saldo insuficiente.");
    expect(alert).toHaveTextContent("O estoque já não tem a quantidade.");
    expect(onError).toHaveBeenCalledWith(failure);
    expect(screen.getByRole("button", { name: "Remover" })).toBeEnabled();
  });

  it("reads the notice with the description only when the host asks for it", async () => {
    const description = "Ele sai da lista de parceiros. Esta ação não pode ser desfeita.";
    const notice = <p>Ele tem saldo no estoque.</p>;
    const { rerender } = render(<Harness onConfirm={vi.fn()} notice={notice} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    const dialog = screen.getByRole("alertdialog");
    expect(dialog).toHaveAccessibleDescription(description);
    rerender(<Harness onConfirm={vi.fn()} notice={notice} noticeDescribes />);
    expect(dialog).toHaveAccessibleDescription(`Ele tem saldo no estoque. ${description}`);
    rerender(<Harness onConfirm={vi.fn()} notice={null} noticeDescribes />);
    expect(dialog).toHaveAccessibleDescription(description);
  });

  it("only says why and closes when the host refuses the action, with the focus still on its button", async () => {
    const props = {
      onConfirm: vi.fn(),
      notice: <p>Só o dono pode remover.</p>,
      confirmText: "João",
      reason: { label: "Motivo", required: "Informe o motivo." },
    };
    const { rerender } = render(<Harness {...props} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    const dialog = screen.getByRole("alertdialog");
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Cancelar" })).toHaveFocus());
    expect(within(dialog).getAllByRole("textbox")).toHaveLength(2);

    rerender(<Harness {...props} refused />);
    expect(dialog).toHaveAccessibleDescription("Só o dono pode remover.");
    expect(within(dialog).queryByRole("textbox")).not.toBeInTheDocument();
    expect(within(dialog).getAllByRole("button").map((button) => button.textContent)).toEqual(["Fechar"]);
    const close = within(dialog).getByRole("button", { name: "Fechar" });
    expect(close).toHaveFocus();
    await userEvent.click(close);
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("moves the focus to Fechar when the refusal takes away the button that had it", async () => {
    const props = { onConfirm: vi.fn(), notice: <p>Só o dono pode remover.</p> };
    const { rerender } = render(<Harness {...props} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Remover" })).toHaveFocus();

    rerender(<Harness {...props} refused />);
    await waitFor(() => expect(screen.getByRole("button", { name: "Fechar" })).toHaveFocus());
  });

  it("shows the host's notice inside the dialog", async () => {
    render(<Harness onConfirm={vi.fn()} notice={<p>A conta a pagar desta compra tem baixa.</p>} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));

    expect(
      within(screen.getByRole("alertdialog")).getByText("A conta a pagar desta compra tem baixa."),
    ).toBeInTheDocument();
  });
});

describe("ConfirmDialog with a reason", () => {
  const reason = { label: "Motivo", required: "Informe o motivo." };

  it("refuses a blank reason on the field, then gives it trimmed", async () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} reason={reason} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    const field = screen.getByRole("textbox", { name: "Motivo" });
    await userEvent.type(field, "   ");
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));

    expect(field).toHaveAccessibleDescription("Informe o motivo.");
    expect(field).toBeInvalid();
    expect(field).toHaveFocus();
    expect(onConfirm).not.toHaveBeenCalled();

    await userEvent.type(field, "Cadastro repetido. ");
    expect(field).toBeValid();
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(onConfirm).toHaveBeenCalledExactlyOnceWith("Cadastro repetido.");
  });

  it("describes the field with the help, until the message of a refusal takes its place", async () => {
    render(<Harness onConfirm={vi.fn()} reason={{ ...reason, help: "Pelo menos 10 caracteres." }} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    const field = screen.getByRole("textbox", { name: "Motivo" });
    expect(field).toHaveAccessibleDescription("Pelo menos 10 caracteres.");
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    expect(field).toHaveAccessibleDescription("Informe o motivo.");
    expect(screen.queryByText("Pelo menos 10 caracteres.")).not.toBeInTheDocument();
  });

  it("shows no field and gives nothing when no reason is asked", async () => {
    const onConfirm = vi.fn();
    render(<Harness onConfirm={onConfirm} />);
    await userEvent.click(screen.getByRole("button", { name: "Remover João" }));
    expect(screen.queryByRole("textbox")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Remover" }));
    expect(onConfirm).toHaveBeenCalledExactlyOnceWith();
  });
});
