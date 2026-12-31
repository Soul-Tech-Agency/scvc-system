import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";

import { TITLE_ID, aSettlement, aTitle } from "../test/factories";
import { giveReason, renderPage, serveTitle } from "../test/helpers";
import { ReverseSettlementDialog } from "./settlement-dialog";
import { TitlePage } from "./title-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const paid = aSettlement({ amount: 100_000, interest: 2_000, discount: 5_000, net: 97_000, settled_on: "2026-11-13" });

let sent: unknown[];

beforeEach(() => {
  sent = [];
  server.use(
    http.delete("/settlements/{id}", async ({ request, response }) => {
      sent.push(await request.json());
      return response(200).json({ data: aSettlement() });
    }),
  );
});

function Reverser({ allowed = true, again = false }: { allowed?: boolean; again?: boolean }) {
  const [open, setOpen] = useState(true);
  return (
    <ReverseSettlementDialog
      settlement={{ ...paid, refund_proof_required: true, can_keep_as_credit: allowed || undefined }}
      receivable
      again={again}
      open={open}
      onOpenChange={setOpen}
      undone={false}
      onReversed={() => undefined}
      onRefresh={() => undefined}
    />
  );
}

async function show(props: Parameters<typeof Reverser>[0] = {}) {
  renderPage(<Reverser {...props} />);
  return screen.findByRole("alertdialog");
}

const keepOption = (dialog: HTMLElement) => within(dialog).getByRole("radio", { name: "Deixar como crédito do cliente" });
const confirm = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Estornar baixa" }));

describe("the money of a sale kept as the customer's credit", () => {
  it("starts on giving the money back, with its proof", async () => {
    const dialog = await show();
    expect(within(dialog).getByRole("radio", { name: "Devolver o dinheiro" })).toBeChecked();
    expect(within(dialog).getByLabelText("Comprovante da devolução")).toBeInTheDocument();
    await giveReason();
    await confirm(dialog);
    expect(await within(dialog).findByText("A baixa não foi estornada.")).toBeInTheDocument();
    expect(sent).toEqual([]);
  });

  it("is chosen by keyboard, asks for no proof and says what stays where", async () => {
    const dialog = await show();
    within(dialog).getByRole("radio", { name: "Devolver o dinheiro" }).focus();
    await userEvent.keyboard("{ArrowDown}");
    await waitFor(() => expect(keepOption(dialog)).toBeChecked());
    expect(within(dialog).queryByLabelText("Comprovante da devolução")).not.toBeInTheDocument();
    expect(dialog.querySelector("[aria-live=polite]")).toHaveTextContent("fica como crédito do cliente");
    expect(dialog).toHaveAccessibleDescription(/o valor de R\$\s970,00 fica como crédito do cliente\. O dinheiro continua na conta/);

    await giveReason("Venda desfeita.");
    await confirm(dialog);
    await waitFor(() => expect(sent).toEqual([{ reason: "Venda desfeita.", to_correct: false, keep_as_credit: true }]));
  });

  it("shows the server's refusal", async () => {
    server.use(
      http.delete("/settlements/{id}", ({ response }) =>
        response(422).json(errorBody("customer_credit_not_allowed", "Só o valor recebido de uma venda.")),
      ),
    );
    const dialog = await show();
    await userEvent.click(keepOption(dialog));
    await giveReason();
    await confirm(dialog);
    expect(await within(dialog).findByText("Só o valor recebido de uma venda.")).toBeInTheDocument();
  });

  it.each([{ allowed: false }, { again: true }])("is not offered with %o", async (props) => {
    const dialog = await show(props);
    expect(within(dialog).queryByRole("radio")).not.toBeInTheDocument();
  });
});

describe("the customer's credit on the bill", () => {
  it("says how much, where it came from and that it isn't used by itself", async () => {
    const title = {
      ...aTitle({ kind: "receivable" }),
      customer_credits: [
        {
          id: "01960000-0000-7000-8000-0000000c0001",
          amount: 97_000,
          title_id: "01960000-0000-7000-8000-0000000c0002",
          title_description: "Venda de milho",
          settled_on: "2026-11-13",
          reason: "Venda desfeita.",
          created_by_name: "Maria",
          created_at: "2026-11-20T12:00:00Z",
        },
      ],
    };
    serveTitle(() => title);
    renderPage(<TitlePage kind="receivable" id={TITLE_ID} />);

    expect(await screen.findByText(/Este cliente tem crédito de R\$\s970,00\. O valor não é descontado sozinho/)).toBeInTheDocument();
    const link = screen.getByRole("link", { name: "Venda de milho" });
    expect(link).toHaveAttribute("href", expect.stringContaining("01960000-0000-7000-8000-0000000c0002"));
    expect(link.closest("li")).toHaveTextContent(/recebido em 13\/11\/2026, da conta a receber Venda de milho.*Deixado como crédito por Maria\. Motivo: Venda desfeita\./);
  });

  it("leaves out why and by whom when the server doesn't say", async () => {
    const credit = {
      id: "01960000-0000-7000-8000-0000000c0001",
      amount: 97_000,
      title_id: "01960000-0000-7000-8000-0000000c0002",
      title_description: "Venda de milho",
      settled_on: "2026-11-13",
      reason: null,
      created_by_name: null,
      created_at: "2026-11-20T12:00:00Z",
    };
    const title = { ...aTitle({ kind: "receivable" }), customer_credits: [credit] };
    serveTitle(() => title);
    renderPage(<TitlePage kind="receivable" id={TITLE_ID} />);
    const item = (await screen.findByRole("link", { name: "Venda de milho" })).closest("li");
    expect(item).not.toHaveTextContent(/Deixado|Motivo|null/);
  });

  it("names the payment the next version made with a credit, and doesn't reverse it", async () => {
    const title = {
      ...aTitle({ kind: "receivable" }),
      settlements: [aSettlement({ kind: "offset", account_id: null, account_name: null, offset_purpose: "credit_use" })],
    };
    serveTitle(() => title);
    renderPage(<TitlePage kind="receivable" id={TITLE_ID} />);
    expect((await screen.findAllByText("Crédito do cliente"))[0]).toBeInTheDocument();
    expect(screen.getAllByText("não movimenta conta")[0]).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Estornar a baixa/ })).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Corrigir/ })).not.toBeInTheDocument();
  });

  it("says nothing without a credit", async () => {
    serveTitle(() => aTitle({ kind: "receivable" }));
    renderPage(<TitlePage kind="receivable" id={TITLE_ID} />);
    expect(await screen.findByRole("heading", { name: "A conta" })).toBeInTheDocument();
    expect(screen.queryByText(/tem crédito de/)).not.toBeInTheDocument();
  });
});
