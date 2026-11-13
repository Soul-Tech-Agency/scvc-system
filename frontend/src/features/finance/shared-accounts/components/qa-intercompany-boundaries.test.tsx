import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";

import { server } from "@/test/msw/server";
import { http } from "@/test/msw/http";

import type { Title } from "../../api/titles";
import { SettlementDialog } from "../../components/settlement-dialog";
import { aTitle, anAccount } from "../../test/factories";
import { renderPage, serveAccounts } from "../../test/helpers";
import { CARD_OFFER, OFFERED_ID, PAYMENT_ID, failure, serveOffered, sharedHttp } from "../test/serve";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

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

async function open(title: Title) {
  renderPage(<Opener title={title} />);
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  return screen.findByRole("dialog", { name: `Dar baixa em ${title.description}` });
}

const NAME = "Pagar com a conta";

describe("QA boundaries of the inter-company baixa (AC-4, AC-12, AC-13)", () => {
  it("switching back to an own account drops the notice and posts to /settlements (regression)", async () => {
    serveAccounts([anAccount()]);
    serveOffered([CARD_OFFER]);
    const hits: string[] = [];
    server.use(
      sharedHttp.post("/intercompany-payments", ({ response }) => {
        hits.push("intercompany");
        return response.untyped(failure(500, "x", "x"));
      }),
      http.post("/settlements", async ({ request, response }) => {
        hits.push(`settlements:${((await request.json()) as { account_id: string }).account_id}`);
        return response.untyped(failure(500, "x", "x"));
      }),
    );
    const dialog = await open(aTitle());
    await userEvent.click(within(dialog).getByRole("combobox", { name: NAME }));
    await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
    expect(within(dialog).getByText("Conta de outra companhia")).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("combobox", { name: NAME }));
    await userEvent.click(await screen.findByRole("option", { name: /Sicredi Principal/ }));
    expect(within(dialog).queryByText("Conta de outra companhia")).not.toBeInTheDocument();
    expect(within(dialog).getByText(/^Sai da conta Sicredi Principal: R\$/, { ignore: "[role=status]" })).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    await waitFor(() => expect(hits).toHaveLength(1));
    expect(hits[0]).toMatch(/^settlements:/);
    expect(hits[0]).not.toContain(OFFERED_ID);
  });

  it("an interest on the offered baixa is part of the debt shown in the notice (net = amount + interest - discount)", async () => {
    serveAccounts([anAccount()]);
    serveOffered([CARD_OFFER]);
    const dialog = await open(aTitle());
    await userEvent.click(within(dialog).getByRole("combobox", { name: NAME }));
    await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: /Juros, multa ou desconto/ }));
    const interest = within(dialog).getByRole("textbox", { name: /Juros e multa/ });
    await userEvent.clear(interest);
    await userEvent.type(interest, "10,00");
    await waitFor(() => expect(within(dialog).getByText(/fica devendo R\$ 1\.850,00/)).toBeInTheDocument());
  });

  it("does not double-submit: the confirm is disabled while the payment is pending (AC-13)", async () => {
    serveAccounts([anAccount()]);
    serveOffered([CARD_OFFER]);
    let calls = 0;
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      sharedHttp.post("/intercompany-payments", async ({ response }) => {
        calls += 1;
        await gate;
        return response.untyped(failure(409, "conflict", "A conta mudou."));
      }),
    );
    const dialog = await open(aTitle());
    await userEvent.click(within(dialog).getByRole("combobox", { name: NAME }));
    await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
    const submit = within(dialog).getByRole("button", { name: "Dar baixa" });
    await userEvent.click(submit);
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Dando baixa…" })).toBeDisabled());
    await userEvent.keyboard("{Enter}");
    release();
    await waitFor(() => expect(calls).toBe(1));
  });

  it("403 on the offered list: the group is not drawn", async () => {
    serveAccounts([anAccount()]);
    server.use(sharedHttp.get("/offered-accounts", ({ response }) => response.untyped(failure(403, "forbidden", "Sem permissão."))));
    const dialog = await open(aTitle());
    await userEvent.click(within(dialog).getByRole("combobox", { name: NAME }));
    await screen.findByRole("listbox");
    expect(screen.queryByText("De outras companhias")).not.toBeInTheDocument();
    expect(screen.queryByText("Não foi possível carregar as contas de outras companhias.")).not.toBeInTheDocument();
  });

  it("draws no group and no loading row while the offers load (L1), only the own accounts", async () => {
    serveAccounts([anAccount()]);
    server.use(sharedHttp.get("/offered-accounts", async () => new Promise(() => undefined)));
    const dialog = await open(aTitle());
    await userEvent.click(within(dialog).getByRole("combobox", { name: NAME }));
    await screen.findByRole("listbox");
    expect(screen.queryByText("De outras companhias")).not.toBeInTheDocument();
    expect(screen.queryByText(/Carregando contas de outras companhias/)).not.toBeInTheDocument();
  });

  it("an offered account withdrawn between picking and paying: 422 puts the text under the field and re-reads the offers", async () => {
    serveAccounts([anAccount()]);
    let reads = 0;
    server.use(
      sharedHttp.get("/offered-accounts", ({ response }) => {
        reads += 1;
        return response(200).json({ data: reads === 1 ? [CARD_OFFER] : [] });
      }),
      sharedHttp.post("/intercompany-payments", ({ response }) =>
        response.untyped(failure(422, "account_not_offered", "Esta conta não está disponível para esta companhia.")),
      ),
    );
    const dialog = await open(aTitle());
    await userEvent.click(within(dialog).getByRole("combobox", { name: NAME }));
    await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));
    expect(await within(dialog).findByText("Esta conta não está disponível para esta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(reads).toBeGreaterThanOrEqual(2));
    // the stale choice must not stay silently payable: after the refetch the notice for the removed account must be gone or the field must flag it
    await waitFor(() => expect(within(dialog).queryByText(/fica devendo/)).not.toBeInTheDocument());
    void PAYMENT_ID;
  });
});
