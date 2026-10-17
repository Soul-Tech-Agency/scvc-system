import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { PaymentAccountSummary, type PaymentAccountSummaryAccount } from "./payment-account-summary";

const BANK: PaymentAccountSummaryAccount = {
  method: "bank_account",
  pix: null,
  bank_account: { bank_code: "237", branch: "0101-5", number: "98765-4", kind: "savings" },
  holder: { name: "Transportes Boa Estrada Ltda", document: "12ABC34501DE35" },
  notes: null,
  primary: false,
};

const PIX: PaymentAccountSummaryAccount = {
  method: "pix",
  pix: { key_type: "random", key: "123e4567-e89b-12d3-a456-426614174000" },
  bank_account: null,
  holder: null,
  notes: "Chave da loja",
  primary: true,
};

function statusWithText() {
  return screen.getAllByRole("status").find((element) => element.textContent !== "");
}

describe("PaymentAccountSummary, what is copied and what is said", () => {
  it.each([
    ["Copiar agência", "Copiado agência", "0101-5", "Agência copiada."],
    ["Copiar número da conta", "Copiado número da conta", "98765-4", "Número da conta copiado."],
  ])("copies with %s, says %s, and never repeats the value", async (name, copiedName, copied, status) => {
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText");
    render(<PaymentAccountSummary account={BANK} partnerName="Pedro" />);

    await user.click(screen.getByRole("button", { name }));

    expect(writeText).toHaveBeenCalledWith(copied);
    expect(await screen.findByRole("button", { name: copiedName })).toBeInTheDocument();
    expect(statusWithText()).toHaveTextContent(status);
    expect(statusWithText()).not.toHaveTextContent(copied);
  });

  it("copies the key of a random PIX exactly as it is", async () => {
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText");
    render(<PaymentAccountSummary account={PIX} partnerName="Pedro" />);

    await user.click(screen.getByRole("button", { name: "Copiar chave PIX" }));

    expect(writeText).toHaveBeenCalledWith("123e4567-e89b-12d3-a456-426614174000");
  });

  it("says nothing and stays on Copiar when the browser refuses to copy", async () => {
    const user = userEvent.setup();
    vi.spyOn(navigator.clipboard, "writeText").mockRejectedValue(new DOMException("negado", "NotAllowedError"));
    render(<PaymentAccountSummary account={PIX} partnerName="Pedro" />);

    await user.click(screen.getByRole("button", { name: "Copiar chave PIX" }));

    await waitFor(() => expect(screen.getByRole("button", { name: "Copiar chave PIX" })).toBeEnabled());
    expect(screen.queryByRole("button", { name: /^Copiado/ })).not.toBeInTheDocument();
    expect(statusWithText()).toBeUndefined();
  });

  it("is reached with the keyboard and used with Enter", async () => {
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText");
    render(<PaymentAccountSummary account={PIX} partnerName="Pedro" />);

    await user.tab();
    expect(screen.getByRole("button", { name: "Copiar chave PIX" })).toHaveFocus();
    await user.keyboard("{Enter}");

    expect(writeText).toHaveBeenCalledTimes(1);
  });

  it("puts the key, the agency, and the account in real text, never in a title, a label, or a link", () => {
    const { container } = render(
      <>
        <PaymentAccountSummary account={PIX} partnerName="Pedro" />
        <PaymentAccountSummary account={BANK} partnerName="Pedro" />
      </>,
    );

    for (const secret of ["123e4567-e89b-12d3-a456-426614174000", "0101-5", "98765-4"]) {
      expect(container).toHaveTextContent(secret);
      for (const element of container.querySelectorAll("[title], [aria-label], [href], [data-value]")) {
        for (const attribute of ["title", "aria-label", "href", "data-value"]) {
          expect(element.getAttribute(attribute) ?? "").not.toContain(secret);
        }
      }
    }
  });

  it("masks the document of a holder that is a company with letters in its number", () => {
    render(<PaymentAccountSummary account={BANK} partnerName="Pedro" />);

    const holder = screen.getByText("Titular", { selector: "dt" }).nextElementSibling;
    expect(holder).toHaveTextContent("Transportes Boa Estrada Ltda · 12.ABC.345/01DE-35");
  });

  it("names the method with its word, and the kind of account, whatever the icon", () => {
    render(<PaymentAccountSummary account={BANK} partnerName="Pedro" />);

    expect(screen.getByText("Conta bancária (TED)")).toBeInTheDocument();
    expect(screen.getByText("237 · Poupança")).toBeInTheDocument();
    expect(screen.queryByText("Principal")).not.toBeInTheDocument();
  });

  it("falls back to the code of a method it does not know instead of breaking", () => {
    render(
      <PaymentAccountSummary
        account={{ ...PIX, method: "cartao", pix: null, primary: false }}
        partnerName="Pedro"
      />,
    );

    expect(screen.getByText("cartao")).toBeInTheDocument();
    expect(screen.getByText("Titular", { selector: "dt" })).toBeInTheDocument();
  });

  it("lists its facts in a description list, with the notes as the last term", () => {
    const { container } = render(<PaymentAccountSummary account={PIX} partnerName="Pedro" />);

    const terms = Array.from(container.querySelectorAll("dt")).map((term) => term.textContent);
    expect(terms).toEqual(["Tipo da chave", "Chave", "Titular", "Observações"]);
    expect(within(container).getByText("Chave da loja")).toBeInTheDocument();
  });
});
