import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import type { Title } from "../../api/titles";
import { SettlementDialog } from "../../components/settlement-dialog";
import { aTitle, anAccount } from "../../test/factories";
import { renderPage, serveAccounts } from "../../test/helpers";
import { CARD_OFFER, PAYMENT_ID, serveOffered, sharedHttp } from "../test/serve";
import { ReverseIntercompanyDialog } from "./reverse-intercompany-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const MESSAGE =
  "O mês 11/2026 está fechado na empresa Fazenda São Carlos. Lançamentos entre empresas precisam do mês aberto nas duas.";

function closed(): Response {
  return Response.json(
    { error: { code: "period_closed", message: MESSAGE, scope: "intercompany", month: "2026-11" } },
    { status: 422 },
  );
}

function Opener({ title }: { title: Title }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <SettlementDialog open={open} onOpenChange={setOpen} title={title} />
    </>
  );
}

async function payWithOffered(options: Parameters<typeof renderPage>[1] = {}) {
  serveAccounts([anAccount()]);
  serveOffered([CARD_OFFER]);
  const posts: unknown[] = [];
  server.use(
    sharedHttp.post("/intercompany-payments", async ({ request, response }) => {
      posts.push(await request.json());
      return response.untyped(closed());
    }),
  );
  const title = aTitle();
  renderPage(<Opener title={title} />, options);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  const dialog = await screen.findByRole("dialog", { name: `Dar baixa em ${title.description}` });
  await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com a conta" }));
  await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
  await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
  return { dialog, posts };
}

function renderReverse(options: Parameters<typeof renderPage>[1] = {}) {
  server.use(sharedHttp.delete("/intercompany-payments/{id}", ({ response }) => response.untyped(closed())));
  renderPage(
    <ReverseIntercompanyDialog
      side="expense"
      paymentId={PAYMENT_ID}
      company="Fazenda São Carlos"
      title="Estornar?"
      description="Descrição"
      open
      onOpenChange={vi.fn()}
      onReversed={vi.fn()}
      onRefresh={vi.fn()}
    />,
    options,
  );
}

describe("intercompany payment refused by a closed month (AC-27)", () => {
  it("shows the API's text in the form with the owner's link and keeps the values", async () => {
    const success = vi.spyOn(notify, "success");
    const { dialog, posts } = await payWithOffered();

    const text = await within(dialog).findByText(MESSAGE);
    const alert = text.closest("[role='alert']");
    expect(alert).not.toBeNull();
    expect(within(alert as HTMLElement).getByRole("link", { name: "Ver fechamento" })).toHaveAttribute(
      "href",
      "/financeiro/fechamento/2026-11",
    );
    expect(posts).toHaveLength(1);
    expect(success).not.toHaveBeenCalled();
    expect(within(dialog).getByRole("textbox", { name: "Valor pago" })).toHaveValue("1.840,00");
    expect(within(dialog).getByRole("combobox", { name: "Pagar com a conta" })).toHaveTextContent("Cartão SCVC");
  });

  it("shows the same text without the link to a member who is not an owner", async () => {
    const { dialog } = await payWithOffered({
      membership: restrictedTo("account:read", "settlement:create", "title:read", "shared_account:use"),
    });

    expect(await within(dialog).findByText(MESSAGE)).toBeInTheDocument();
    expect(within(dialog).queryByRole("link", { name: "Ver fechamento" })).not.toBeInTheDocument();
  });

  it("clears the refusal when the user tries again", async () => {
    const { dialog } = await payWithOffered();
    await within(dialog).findByText(MESSAGE);
    server.use(sharedHttp.post("/intercompany-payments", () => new Promise<never>(() => undefined)));

    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

    await waitFor(() => expect(within(dialog).queryByText(MESSAGE)).not.toBeInTheDocument());
  });

  it("shows the API's text on the estorno with the owner's link", async () => {
    renderReverse();

    await userEvent.click(await screen.findByRole("button", { name: "Estornar baixa" }));

    const text = await screen.findByText(MESSAGE);
    const alert = text.closest("[role='alert']") as HTMLElement;
    expect(within(alert).getByRole("link", { name: "Ver fechamento" })).toHaveAttribute(
      "href",
      "/financeiro/fechamento/2026-11",
    );
  });

  it("shows the estorno's text without the link to a member who is not an owner", async () => {
    renderReverse({ membership: restrictedTo("settlement:delete", "title:read", "shared_account:use") });

    await userEvent.click(await screen.findByRole("button", { name: "Estornar baixa" }));

    expect(await screen.findByText(MESSAGE)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Ver fechamento" })).not.toBeInTheDocument();
  });
});
