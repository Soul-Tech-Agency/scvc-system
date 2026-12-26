import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { useState } from "react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";

import { cardKeys } from "../api/keys";
import { useTitle, type Title } from "../api/titles";
import { CASH_ID, TITLE_ID, aCashBox, aDebitCard, aSettlement, aTitle, anAccount, anInstallment } from "../test/factories";
import { renderPage, serveAccounts, serveCards, serveTitle } from "../test/helpers";
import { SettlementDialog } from "./settlement-dialog";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
const CONFLICT = "Esta conta foi alterada por outra pessoa. Atualize e tente de novo.";
const TOTAL = 184_000;
const OFFERED_ID = "01960000-0000-7000-8000-0000000000c9";

type Body = { title_id: string; account_id: string; card_id?: string; amount: number; version: number };
type Answer = "sent" | "dropped" | "dropped before saving";

function serveSettlements(kind: "payable" | "receivable" = "payable") {
  const world = {
    answer: "sent" as Answer,
    resent: false,
    version: 3,
    paid: 0,
    sent: [] as { key: string | null; company: string | null; body: Body }[],
    saved: new Map<string, string>(),
    wait: Promise.resolve(),
    title: () =>
      aTitle({
        kind,
        version: world.version,
        installments: [anInstallment({ amount: TOTAL, settled: world.paid, open: TOTAL - world.paid })],
      }),
  };
  serveAccounts([anAccount()]);
  serveTitle(world.title);
  const register = async (request: Request, data: unknown) => {
    const text = `${new URL(request.url).pathname} ${await request.text()}`;
    const key = String(request.headers.get("Idempotency-Key"));
    const body = JSON.parse(text.slice(text.indexOf(" "))) as Body;
    world.sent.push({ key, company: request.headers.get("X-Company-Id"), body });
    await world.wait;
    if (world.answer === "dropped before saving") return HttpResponse.error();
    if (world.resent) world.saved.set(key, text);
    const earlier = world.saved.get(key);
    const reply = (status: number, json: unknown) =>
      world.answer === "sent" ? Response.json(json, { status }) : HttpResponse.error();
    if (earlier !== undefined) {
      return earlier === text ? reply(200, { data }) : reply(422, errorBody("idempotency_key_reused", REUSED));
    }
    if (body.version !== world.version) return reply(409, errorBody("conflict", "A conta mudou."));
    world.saved.set(key, text);
    world.version += 1;
    world.paid += body.amount;
    return reply(201, { data });
  };
  server.use(
    http.post("/settlements", async ({ request, response }) =>
      response.untyped(await register(request, aSettlement({ id: "first" }))),
    ),
    http.post("/intercompany-payments", async ({ request, response }) =>
      response.untyped(await register(request, { id: "pay-1" })),
    ),
    http.get("/offered-accounts", ({ response }) =>
      response.untyped(
        Response.json({
          data: [{ account_id: OFFERED_ID, account_name: "Cartão SCVC", company_id: "c9", company_name: "Fazenda São Carlos" }],
        }),
      ),
    ),
  );
  return world;
}

function Page({ onSettled }: { onSettled?: () => void }) {
  const title = useTitle(TITLE_ID);
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Abrir
      </button>
      <SettlementDialog open={open} onOpenChange={setOpen} title={title.data ?? null} onSettled={onSettled} />
    </>
  );
}

function Row({ title }: { title: Title }) {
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

async function openDialog() {
  await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
  const dialog = await screen.findByRole("dialog", { name: /^Dar baixa em/ });
  await waitFor(() =>
    expect(within(dialog).getByRole("combobox", { name: /Pagar com|Receber na conta/ })).toHaveTextContent(
      "Sicredi Principal",
    ),
  );
  return dialog;
}

async function typeAmount(dialog: HTMLElement, digits: string) {
  const value = within(dialog).getByRole("textbox", { name: /Valor pago|Valor recebido/ });
  await userEvent.clear(value);
  await userEvent.type(value, digits);
}

const give = (dialog: HTMLElement) => userEvent.click(within(dialog).getByRole("button", { name: "Dar baixa" }));

async function lose(world: ReturnType<typeof serveSettlements>, dialog: HTMLElement, answer: Answer = "dropped") {
  world.answer = answer;
  await give(dialog);
  await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(LOST));
  world.answer = "sent";
}

function hold(world: ReturnType<typeof serveSettlements>) {
  let release: () => void = () => undefined;
  world.wait = new Promise<void>((resolve) => (release = resolve));
  return () => release();
}

const closed = () => waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());

describe("SettlementDialog: sending again", () => {
  beforeEach(() => {
    vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
  });

  it.each([
    ["payable", "184000"],
    ["payable", "50000"],
    ["receivable", "184000"],
    ["receivable", "50000"],
  ] as const)("says a %s of %s cents was already saved when the answer was lost", async (kind, digits) => {
    const world = serveSettlements(kind);
    const info = vi.spyOn(notify, "info");
    renderPage(<Page />);
    const dialog = await openDialog();
    await typeAmount(dialog, digits);
    await lose(world, dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveFocus());

    await give(dialog);
    await closed();
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(world.saved.size).toBe(1);
    expect(world.sent[1]).toEqual(world.sent[0]);
  });

  it("reads the conta and the balances again after a lost answer", async () => {
    const world = serveSettlements();
    const { queryClient } = renderPage(<Page />);
    const dialog = await openDialog();
    const read = vi.spyOn(queryClient, "invalidateQueries");
    await lose(world, dialog);

    const keys = read.mock.calls.map(([filters]) => JSON.stringify(filters?.queryKey));
    expect(keys).toEqual(expect.arrayContaining([expect.stringContaining("titles"), expect.stringContaining("accounts")]));
  });

  it("shows the conflict only when the first try saved nothing, and then pays with the same key", async () => {
    const world = serveSettlements();
    const success = vi.spyOn(notify, "success");
    renderPage(<Page />);
    const dialog = await openDialog();
    await typeAmount(dialog, "50000");
    await lose(world, dialog, "dropped before saving");
    world.version = 7;
    world.paid = 10_000;
    await give(dialog);
    expect(await within(dialog).findByText(CONFLICT)).toBeInTheDocument();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(await within(dialog).findByText(/falta R\$\s1\.740,00/)).toBeInTheDocument();
    expect(within(dialog).queryByText(CONFLICT)).not.toBeInTheDocument();
    await give(dialog);
    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada."));

    expect(new Set(world.sent.map((each) => each.key)).size).toBe(1);
    expect(world.sent.at(-1)?.body.version).toBe(7);
    expect(world.saved.size).toBe(1);
  });

  it("keeps the version the form was opened with", async () => {
    const world = serveSettlements();
    const { queryClient } = renderPage(<Page />);
    const dialog = await openDialog();
    await typeAmount(dialog, "50000");
    world.version = 7;
    world.paid = 50_000;
    await act(() => queryClient.invalidateQueries());
    await give(dialog);

    expect(await within(dialog).findByText(CONFLICT)).toBeInTheDocument();
    expect(world.sent.map((each) => each.body.version)).toEqual([3]);
    expect(world.saved.size).toBe(0);
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(await within(dialog).findByText(/falta R\$\s1\.340,00/)).toBeInTheDocument();
    await give(dialog);
    await closed();
    expect(world.sent.at(-1)?.body.version).toBe(7);
  });

  it("keeps the version the form was opened with when Atualizar can't read the conta", async () => {
    const world = serveSettlements();
    const { queryClient } = renderPage(<Page />);
    const dialog = await openDialog();
    world.version = 7;
    await give(dialog);
    server.use(
      http.get("/titles/{id}", ({ response }) => response(404).json(errorBody("not_found", "Registro não encontrado."))),
    );
    await userEvent.click(await within(dialog).findByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(within(dialog).queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument());
    await waitFor(() => expect(queryClient.isFetching()).toBe(0));
    serveTitle(world.title);
    await act(() => queryClient.invalidateQueries());
    await give(dialog);
    expect(await within(dialog).findByText(CONFLICT)).toBeInTheDocument();
    expect(world.sent.map((each) => each.body.version)).toEqual([3, 3]);
  });

  it("registers two equal parts, each with its own key", async () => {
    const world = serveSettlements();
    renderPage(<Page />);
    for (const count of [1, 2]) {
      const dialog = await openDialog();
      await typeAmount(dialog, "50000");
      await give(dialog);
      await closed();
      await waitFor(() => expect(world.saved.size).toBe(count));
    }

    expect(world.paid).toBe(100_000);
  });

  it("offers the conta and 'Registrar outro' for another value, also in a list that keeps the old conta", async () => {
    const world = serveSettlements();
    const success = vi.spyOn(notify, "success");
    renderPage(<Row title={world.title()} />);
    const dialog = await openDialog();
    await typeAmount(dialog, "50000");
    await lose(world, dialog);
    await typeAmount(dialog, "60000");
    await give(dialog);

    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(REUSED));
    expect(within(dialog).getByRole("link", { name: "Ver a conta a pagar (abre em outra aba)" })).toHaveAttribute(
      "href",
      `/financeiro/contas-a-pagar/${TITLE_ID}`,
    );
    await waitFor(() => expect(within(dialog).getByText(/falta R\$\s1\.340,00/)).toBeInTheDocument());
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar outro" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada."));
    expect(world.sent[2].key).not.toBe(world.sent[0].key);
    expect(world.sent[2].body.version).toBe(4);
    expect(world.paid).toBe(110_000);
  });

  it("stays open on Esc while sending, and keeps the key when closed after a lost answer", async () => {
    const world = serveSettlements();
    renderPage(<Page />);
    const dialog = await openDialog();
    const release = hold(world);
    world.answer = "dropped before saving";
    await give(dialog);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    release();
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(LOST));
    world.answer = "sent";
    await userEvent.keyboard("{Escape}");
    await closed();

    await give(await openDialog());
    await closed();
    expect(world.sent[1].key).toBe(world.sent[0].key);
  });

  it("does not use the pending key of a conta in another conta", async () => {
    const world = serveSettlements();
    const first = renderPage(<Row title={world.title()} />);
    await lose(world, await openDialog(), "dropped before saving");
    first.unmount();

    renderPage(<Row title={{ ...world.title(), id: "other" }} />);
    await give(await openDialog());
    await closed();
    expect(world.sent[1].key).not.toBe(world.sent[0].key);
  });

  it("keeps the key of the company the dialog opened with", async () => {
    const world = serveSettlements();
    setActiveCompanyId("c1");
    const membership = { member_id: "m1", role: "owner" as const, permissions: [] };
    function Switcher() {
      const [id, setId] = useState("c1");
      return (
        <ActiveCompanyProvider value={{ company: aCompany({ id }), membership, userId: "u1" }}>
          <Row title={world.title()} />
          <button type="button" data-testid="switch" onClick={() => setId("c2")} />
        </ActiveCompanyProvider>
      );
    }
    renderPage(<Switcher />);
    const dialog = await openDialog();
    await lose(world, dialog);
    act(() => screen.getByTestId("switch").click());
    await give(dialog);
    await closed();

    expect(world.sent.map((each) => each.company)).toEqual(["c1", "c1"]);
    expect(world.sent[1].key).toBe(world.sent[0].key);
  });

  it("shares the pending key with the payment from another company's account", async () => {
    const world = serveSettlements();
    const info = vi.spyOn(notify, "info");
    renderPage(<Page />);
    const dialog = await openDialog();
    await lose(world, dialog);
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com" }));
    await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(REUSED));

    expect(world.sent[1].key).toBe(world.sent[0].key);
    expect(world.saved.size).toBe(1);
    expect(info).not.toHaveBeenCalled();
  });

  it("says a payment from another company's account was already saved", async () => {
    const world = serveSettlements();
    const info = vi.spyOn(notify, "info");
    renderPage(<Page />);
    const dialog = await openDialog();
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com" }));
    await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
    await lose(world, dialog);
    await give(dialog);
    await closed();

    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(world.saved.size).toBe(1);
  });

  async function openWithCard() {
    await userEvent.click(screen.getByRole("button", { name: "Abrir" }));
    const dialog = await screen.findByRole("dialog", { name: /^Dar baixa em/ });
    await pickPayer(dialog, /^Cartão da oficina/);
    return dialog;
  }

  async function pickPayer(dialog: HTMLElement, option: RegExp) {
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com" }));
    await userEvent.click(await screen.findByRole("option", { name: option }));
  }

  it("says a baixa paid with a card was already saved, and moves the money once", async () => {
    const world = serveSettlements();
    serveCards([aDebitCard()]);
    const info = vi.spyOn(notify, "info");
    renderPage(<Page />);
    const dialog = await openWithCard();
    await lose(world, dialog);
    await give(dialog);
    await closed();

    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(world.sent[0].body.card_id).toBe(aDebitCard().id);
    expect(world.sent[1]).toEqual(world.sent[0]);
    expect(world.paid).toBe(TOTAL);
  });

  const MOVED = aDebitCard({ bank_account_id: CASH_ID, bank_account_name: "Outro banco" });

  it.each([
    ["changed account", [MOVED]],
    ["was removed", []],
  ])("sends the first body again after a lost answer when the debit card %s", async (_case, cardsNow) => {
    const world = serveSettlements();
    serveAccounts([anAccount(), aCashBox({ name: "Outro banco" })]);
    serveCards([aDebitCard()]);
    const info = vi.spyOn(notify, "info");
    const { queryClient } = renderPage(<Page />);
    const dialog = await openWithCard();
    await lose(world, dialog);
    serveCards(cardsNow);
    await act(() => queryClient.invalidateQueries({ queryKey: cardKeys.all }));
    expect(within(dialog).getByRole("combobox", { name: "Pagar com" })).toHaveTextContent("Cartão da oficina");
    await give(dialog);
    await closed();

    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(world.sent[1]).toEqual(world.sent[0]);
    expect(world.paid).toBe(TOTAL);
  });

  it("asks for the card again when it changed account and the first try saved nothing", async () => {
    const message = "O cartão mudou de conta. Escolha o cartão de novo.";
    const world = serveSettlements();
    serveAccounts([anAccount(), aCashBox({ name: "Outro banco" })]);
    serveCards([aDebitCard()]);
    const { queryClient } = renderPage(<Page />);
    const dialog = await openWithCard();
    await lose(world, dialog, "dropped before saving");
    serveCards([MOVED]);
    await act(() => queryClient.invalidateQueries({ queryKey: cardKeys.all }));
    server.use(
      http.post(
        "/settlements",
        async ({ request, response }) => {
          world.sent.push({
            key: request.headers.get("Idempotency-Key"),
            company: request.headers.get("X-Company-Id"),
            body: (await request.json()) as Body,
          });
          return response.untyped(Response.json(errorBody("card_account_changed", message), { status: 409 }));
        },
        { once: true },
      ),
    );
    await give(dialog);
    const field = within(dialog).getByRole("combobox", { name: "Pagar com" });
    await waitFor(() => expect(field).toHaveAccessibleDescription(new RegExp(message)));
    expect(field).not.toHaveTextContent("Cartão da oficina");
    expect(world.sent).toHaveLength(2);
    expect(world.sent[1]).toEqual(world.sent[0]);
    await pickPayer(dialog, /^Cartão da oficina/);
    await give(dialog);
    await closed();

    expect(world.sent[2].key).toBe(world.sent[0].key);
    expect(world.sent[2].body).toMatchObject({ account_id: CASH_ID, card_id: MOVED.id });
    expect(world.paid).toBe(TOTAL);
  });

  it("sends the card as it is now with 'Registrar outro'", async () => {
    const world = serveSettlements();
    serveAccounts([anAccount(), aCashBox({ name: "Outro banco" })]);
    serveCards([aDebitCard()]);
    const { queryClient } = renderPage(<Page />);
    const dialog = await openWithCard();
    await typeAmount(dialog, "50000");
    await lose(world, dialog);
    serveCards([MOVED]);
    await act(() => queryClient.invalidateQueries({ queryKey: cardKeys.all }));
    await typeAmount(dialog, "60000");
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(REUSED));
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar outro" }));
    await closed();

    expect(world.sent).toHaveLength(3);
    expect(world.sent[2].key).not.toBe(world.sent[0].key);
    expect(world.sent[2].body).toMatchObject({ account_id: CASH_ID, card_id: MOVED.id });
    expect(world.paid).toBe(110_000);
  });

  it("asks for another choice with 'Registrar outro' when the card left the list", async () => {
    const world = serveSettlements();
    serveCards([aDebitCard()]);
    const { queryClient } = renderPage(<Page />);
    const dialog = await openWithCard();
    await typeAmount(dialog, "50000");
    await lose(world, dialog);
    serveCards([]);
    await act(() => queryClient.invalidateQueries({ queryKey: cardKeys.all }));
    await typeAmount(dialog, "60000");
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(REUSED));
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar outro" }));

    const field = within(dialog).getByRole("combobox", { name: "Pagar com" });
    await waitFor(() => expect(field).toHaveAccessibleDescription(/Escolha a conta/));
    expect(world.sent).toHaveLength(2);
    expect(world.paid).toBe(50_000);
  });

  it("asks after a lost answer when another card is chosen", async () => {
    const world = serveSettlements();
    serveCards([aDebitCard(), aDebitCard({ id: "other-card", name: "Cartão do posto" })]);
    renderPage(<Page />);
    const dialog = await openWithCard();
    await lose(world, dialog);
    await pickPayer(dialog, /^Cartão do posto/);
    await give(dialog);

    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(REUSED));
    expect(world.sent[1].key).toBe(world.sent[0].key);
    expect(world.saved.size).toBe(1);
  });

  async function attach(dialog: HTMLElement) {
    await userEvent.click(within(dialog).getByRole("button", { name: /Comprovante \(opcional\)/ }));
    await userEvent.upload(
      dialog.querySelector("input[type=file]") as HTMLInputElement,
      new File(["%PDF"], "pix.pdf", { type: "application/pdf" }),
    );
    await waitFor(() => expect(within(dialog).getByText("pix.pdf")).toBeInTheDocument());
  }

  it("attaches the comprovante to the baixa saved first", async () => {
    const world = serveSettlements();
    const uploads: string[] = [];
    server.use(
      http.post("/documents", async ({ request, response }) => {
        uploads.push(await request.text());
        return response.untyped(Response.json({ data: { id: "doc" } }, { status: 201 }));
      }),
    );
    const info = vi.spyOn(notify, "info");
    const success = vi.spyOn(notify, "success");
    renderPage(<Page />);
    const dialog = await openDialog();
    await attach(dialog);
    await lose(world, dialog);
    expect(uploads).toEqual([]);
    await give(dialog);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada. Comprovante anexado."));
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(uploads).toHaveLength(1);
    expect(uploads[0]).toContain("first");
    expect(world.saved.size).toBe(1);
  });

  it.each([
    { from: "a list that keeps the old conta", receipt: false, message: ALREADY_SAVED },
    { from: "a list that keeps the old conta", receipt: true, message: ALREADY_SAVED },
    { from: "the conta read again", receipt: false, message: REUSED },
    { from: "the conta read again", receipt: true, message: REUSED },
  ])("asks in a dialog opened again from $from (comprovante: $receipt)", async ({ from, receipt, message }) => {
    const world = serveSettlements();
    const uploads: string[] = [];
    server.use(
      http.post("/documents", async ({ request, response }) => {
        uploads.push(await request.text());
        return response.untyped(Response.json({ data: { id: "doc" } }, { status: 201 }));
      }),
    );
    const info = vi.spyOn(notify, "info");
    const success = vi.spyOn(notify, "success");
    renderPage(from.startsWith("a list") ? <Row title={world.title()} /> : <Page />);
    const first = await openDialog();
    await typeAmount(first, "50000");
    await lose(world, first);
    await userEvent.keyboard("{Escape}");
    await closed();

    const dialog = await openDialog();
    await typeAmount(dialog, "50000");
    if (receipt) await attach(dialog);
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(message));
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveFocus());
    expect(within(dialog).getByRole("link", { name: "Ver a conta a pagar (abre em outra aba)" })).toBeInTheDocument();
    expect(await within(dialog).findByText(/falta R\$\s1\.340,00/)).toBeInTheDocument();
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(REUSED));
    expect(world.sent[2].key).toBe(world.sent[0].key);
    expect(uploads).toEqual([]);
    expect(info).not.toHaveBeenCalled();
    expect(success).not.toHaveBeenCalled();
    expect(world.paid).toBe(50_000);

    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar outro" }));
    await closed();
    expect(world.paid).toBe(100_000);
    expect(uploads).toHaveLength(receipt ? 1 : 0);
  });

  it("asks in a dialog opened again also after another lost answer in it, without sending the comprovante", async () => {
    const world = serveSettlements();
    const uploads: string[] = [];
    server.use(
      http.post("/documents", async ({ request, response }) => {
        uploads.push(await request.text());
        return response.untyped(Response.json({ data: { id: "doc" } }, { status: 201 }));
      }),
    );
    const info = vi.spyOn(notify, "info");
    renderPage(<Row title={world.title()} />);
    await lose(world, await openDialog());
    await userEvent.keyboard("{Escape}");
    await closed();

    const dialog = await openDialog();
    await attach(dialog);
    await lose(world, dialog);
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    expect(uploads).toEqual([]);
    expect(info).not.toHaveBeenCalled();
    expect(world.saved.size).toBe(1);
  });

  it("asks when a first request was already saved, and keeps its key", async () => {
    const world = serveSettlements();
    renderPage(<Row title={world.title()} />);
    const dialog = await openDialog();
    world.resent = true;
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    world.resent = false;
    await give(dialog);
    await waitFor(() => expect(world.sent).toHaveLength(2));
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveFocus());
    expect(world.sent[1].key).toBe(world.sent[0].key);
    expect(world.saved.size).toBe(1);
  });

  it("forgets the lost answer after 'Registrar outro'", async () => {
    const world = serveSettlements();
    const info = vi.spyOn(notify, "info");
    renderPage(<Row title={world.title()} />);
    const dialog = await openDialog();
    await typeAmount(dialog, "50000");
    await lose(world, dialog);
    await typeAmount(dialog, "60000");
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(REUSED));
    world.resent = true;
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    expect(info).not.toHaveBeenCalled();
  });

  it("answers a conflict to 'Registrar outro' while the conta was not read again", async () => {
    const world = serveSettlements();
    renderPage(<Row title={world.title()} />);
    const dialog = await openDialog();
    await typeAmount(dialog, "50000");
    await lose(world, dialog);
    let release: () => void = () => undefined;
    const reading = new Promise<void>((resolve) => (release = resolve));
    server.use(
      http.get("/titles/{id}", async ({ response }) => {
        await reading;
        return response.untyped(Response.json({ data: world.title() }));
      }),
    );
    await typeAmount(dialog, "60000");
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(REUSED));
    await userEvent.click(within(dialog).getByRole("button", { name: "Registrar outro" }));
    expect(await within(dialog).findByText(CONFLICT)).toBeInTheDocument();
    expect(world.paid).toBe(50_000);

    release();
    await userEvent.click(within(dialog).getByRole("button", { name: "Atualizar" }));
    expect(await within(dialog).findByText(/falta R\$\s1\.340,00/)).toBeInTheDocument();
    await give(dialog);
    await closed();
    expect(world.paid).toBe(110_000);
  });

  async function chooseOffered(dialog: HTMLElement) {
    await userEvent.click(within(dialog).getByRole("combobox", { name: "Pagar com" }));
    await userEvent.click(await screen.findByRole("option", { name: /Cartão SCVC/ }));
  }

  it("asks in a dialog opened again after a payment from another company's account", async () => {
    const world = serveSettlements();
    const info = vi.spyOn(notify, "info");
    renderPage(<Row title={world.title()} />);
    const first = await openDialog();
    await chooseOffered(first);
    await lose(world, first);
    await userEvent.keyboard("{Escape}");
    await closed();

    const dialog = await openDialog();
    await chooseOffered(dialog);
    await give(dialog);
    await waitFor(() => expect(within(dialog).getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    expect(info).not.toHaveBeenCalled();
    expect(world.saved.size).toBe(1);
  });

  it("stays open on Esc and on the X while another company's account is paying", async () => {
    const world = serveSettlements();
    renderPage(<Page />);
    const dialog = await openDialog();
    await chooseOffered(dialog);
    const release = hold(world);
    await give(dialog);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    await userEvent.keyboard("{Escape}");
    await userEvent.click(within(dialog).getByRole("button", { name: "Fechar" }));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    release();
    await closed();
  });

  it.each([
    ["the company's own account", "/settlements"],
    ["another company's account", "/intercompany-payments"],
  ] as const)("reads the conta again when the value passes what is owed (%s)", async (_from, path) => {
    const world = serveSettlements();
    renderPage(<Row title={world.title()} />);
    const dialog = await openDialog();
    if (path === "/intercompany-payments") await chooseOffered(dialog);
    world.paid = 100_000;
    server.use(
      http.post(path, ({ response }) =>
        response.untyped(
          Response.json(errorBody("settlement_exceeds_installment", "O valor passa do que falta."), { status: 422 }),
        ),
      ),
    );
    await give(dialog);

    expect(await within(dialog).findByText(/falta R\$\s840,00/)).toBeInTheDocument();
  });

  it("says the baixa has no comprovante when the upload fails after the member left", async () => {
    const world = serveSettlements();
    server.use(
      http.post("/documents", ({ response }) =>
        response.untyped(Response.json(errorBody("internal", "Falhou."), { status: 500 })),
      ),
    );
    const success = vi.spyOn(notify, "success");
    const { unmount } = renderPage(<Page />);
    const dialog = await openDialog();
    await attach(dialog);
    const release = hold(world);
    await give(dialog);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    unmount();
    release();

    await waitFor(() => expect(success).toHaveBeenCalledWith("Baixa registrada. Sem comprovante."));
  });

  it("tells of the late answer in a toast after the member left", async () => {
    const world = serveSettlements();
    const error = vi.spyOn(notify, "error");
    const success = vi.spyOn(notify, "success");
    const onSettled = vi.fn();
    for (const answer of ["dropped before saving", "sent"] as const) {
      const { unmount } = renderPage(<Page onSettled={onSettled} />);
      const dialog = await openDialog();
      const release = hold(world);
      world.answer = answer;
      const sent = world.sent.length;
      await give(dialog);
      await waitFor(() => expect(world.sent).toHaveLength(sent + 1));
      unmount();
      release();
      await waitFor(() => expect(answer === "sent" ? success : error).toHaveBeenCalled());
    }

    expect(error).toHaveBeenCalledExactlyOnceWith(LOST);
    expect(success).toHaveBeenCalledExactlyOnceWith("Baixa registrada.");
    expect(onSettled).not.toHaveBeenCalled();
  });
});
