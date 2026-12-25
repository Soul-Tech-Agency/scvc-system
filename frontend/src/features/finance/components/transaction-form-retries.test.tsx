import { configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { expectTrailWithoutLink } from "@/test/register-retries";
import { renderInCompany, restrictedTo } from "@/test/render";

import { financeAccountKeys, transactionKeys } from "../api/keys";
import { ACCOUNT_ID, INCOME_ID, aCashBox, aCategory, aTransaction, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCategories } from "../test/helpers";
import { TransactionFormPage } from "./transaction-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
const SUBMIT = "Registrar saída";
const TRANSFER = "Transferir";
const URL_PARAMS = `?tipo=saida&conta=${ACCOUNT_ID}`;

function serveTransactions() {
  serveAccounts([anAccount(), aCashBox()]);
  serveCategories([aCategory(), aCategory({ id: INCOME_ID, name: "Outras receitas", kind: "income" })]);
  const world = {
    answers: true,
    resent: false,
    sent: [] as string[],
    saved: new Map<string, string>(),
    wait: Promise.resolve(),
  };
  const register = async (request: Request, data: unknown) => {
    const key = String(request.headers.get("Idempotency-Key"));
    const body = `${new URL(request.url).pathname} ${await request.text()}`;
    world.sent.push(key);
    await world.wait;
    if (world.resent) world.saved.set(key, body);
    const earlier = world.saved.get(key);
    if (earlier === undefined) world.saved.set(key, body);
    if (!world.answers) return HttpResponse.error();
    if (earlier === undefined) return Response.json({ data }, { status: 201 });
    if (earlier !== body) return Response.json(errorBody("idempotency_key_reused", REUSED), { status: 422 });
    return Response.json({ data }, { status: 200 });
  };
  server.use(
    http.post("/transactions", async ({ request, response }) =>
      response.untyped(await register(request, aTransaction())),
    ),
    http.post("/accounts/{id}/transfer", async ({ request, response }) =>
      response.untyped(
        await register(request, { transfer_id: "t1", outgoing: aTransaction(), incoming: aTransaction() }),
      ),
    ),
  );
  return world;
}

async function choose(field: string, option: string) {
  await userEvent.click(screen.getByRole("combobox", { name: field }));
  await userEvent.click(await screen.findByRole("option", { name: new RegExp(`^${option}`) }));
}

async function fill() {
  await waitFor(() => expect(screen.getByRole("combobox", { name: "Conta" })).toHaveTextContent("Sicredi Principal"));
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "3800");
  await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Tarifa bancária");
  await choose("Categoria", "Energia");
}

const press = (name: string) => userEvent.click(screen.getAllByRole("button", { name })[0]);
const openForm = (searchParams = URL_PARAMS) => renderPage(<TransactionFormPage />, { searchParams });
const openTransfer = () => openForm(`?tipo=transferencia&conta=${ACCOUNT_ID}`);
const alertSays = (message: string) =>
  waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(message));

async function fillTransfer() {
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Sai da conta" })).toHaveTextContent("Sicredi Principal"),
  );
  await choose("Entra na conta", "Caixa");
  await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "3800");
}

async function lose(world: ReturnType<typeof serveTransactions>, submit = SUBMIT) {
  world.answers = false;
  await press(submit);
  await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(LOST));
  world.answers = true;
}

describe("TransactionFormPage: sending again", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => vi.restoreAllMocks());

  it("asks in a form opened again, and registers another only when asked", async () => {
    const world = serveTransactions();
    const info = vi.spyOn(notify, "info");
    const { unmount, queryClient } = openForm();
    await fill();
    const read = vi.spyOn(queryClient, "invalidateQueries");
    await lose(world);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
    expect(JSON.stringify(read.mock.calls)).toContain("accounts");
    unmount();

    openForm();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    await press("Registrar e adicionar outro");
    await waitFor(() => expect(world.sent).toHaveLength(3));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Tarifa bancária");
    expect(info).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
    expect(world.saved.size).toBe(1);

    await press("Registrar outro");
    expect(await screen.findByText("Saída registrada. Formulário limpo.")).toBeInTheDocument();
    expect(world.saved.size).toBe(2);
  });

  it("leaves the form when the answer was lost in it", async () => {
    const world = serveTransactions();
    const info = vi.spyOn(notify, "info");
    openForm();
    await fill();
    await lose(world);
    await press(SUBMIT);

    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(world.saved.size).toBe(1);
  });

  it("keeps the key when the kind changes, and registers as new only when asked", async () => {
    const world = serveTransactions();
    const success = vi.spyOn(notify, "success");
    openForm();
    await fill();
    await lose(world);
    await userEvent.click(screen.getByRole("radio", { name: /Entrada/ }));
    await choose("Categoria", "Outras receitas");
    await press("Registrar entrada");
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(REUSED));
    expect(world.saved.size).toBe(1);
    expect(screen.getByRole("link", { name: "Ver lançamentos (abre em outra aba)" })).toHaveAttribute(
      "href",
      "/financeiro/lancamentos",
    );

    await press("Registrar outro");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Entrada registrada."));
    expect(world.saved.size).toBe(2);
  });

  it("offers no list to who can't open it", async () => {
    const world = serveTransactions();
    world.resent = true;
    renderPage(<TransactionFormPage />, {
      searchParams: URL_PARAMS,
      membership: restrictedTo("transaction:create", "account:read", "category:read"),
    });
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    expect(screen.getByRole("button", { name: "Registrar outro" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Ver lançamentos/ })).not.toBeInTheDocument();
  });

  it("takes who can't read the list to the start page after a success", async () => {
    serveTransactions();
    const success = vi.spyOn(notify, "success");
    renderPage(<TransactionFormPage />, {
      searchParams: URL_PARAMS,
      membership: restrictedTo("transaction:create", "account:read", "category:read"),
    });
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
    expect(router.push).toHaveBeenCalledTimes(1);
    expect(success).toHaveBeenCalledWith("Saída registrada.");
  });

  it("takes who can't read the list to the start page from Cancelar", async () => {
    serveTransactions();
    renderPage(<TransactionFormPage />, {
      searchParams: URL_PARAMS,
      membership: restrictedTo("transaction:create", "account:read", "category:read"),
    });
    await press("Cancelar");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
    expectTrailWithoutLink("Lançamentos");
  });

  it("keeps 'adicionar outro' and says in the cleared form that it was already saved", async () => {
    const world = serveTransactions();
    openForm();
    await fill();
    await lose(world);
    await press("Registrar e adicionar outro");

    expect(await screen.findByText(`${ALREADY_SAVED} Formulário limpo.`)).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
    expect(world.saved.size).toBe(1);
  });

  it.each([
    ["lost", LOST],
    ["saved", "Saída registrada."],
  ])("tells of a late answer (%s) in a toast and stays where the member is", async (ending, message) => {
    const world = serveTransactions();
    const toast = vi.spyOn(notify, ending === "lost" ? "error" : "success");
    let release: () => void = () => undefined;
    world.wait = new Promise<void>((resolve) => (release = resolve));
    world.answers = ending !== "lost";
    const { unmount } = openForm();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    unmount();
    release();

    await waitFor(() => expect(toast).toHaveBeenCalledExactlyOnceWith(message));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(router.push).not.toHaveBeenCalled();
  });

  it("sends a transfer again with the same key and rereads both accounts after a lost answer", async () => {
    const world = serveTransactions();
    const info = vi.spyOn(notify, "info");
    const { queryClient } = openTransfer();
    await fillTransfer();
    const read = vi.spyOn(queryClient, "invalidateQueries");
    await lose(world, TRANSFER);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
    const keys = read.mock.calls.map(([filters]) => filters?.queryKey);
    expect(keys).toEqual(expect.arrayContaining([financeAccountKeys.all, transactionKeys.all]));

    await press(TRANSFER);
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(world.sent[1]).toBe(world.sent[0]);
    expect(world.saved.size).toBe(1);
  });

  it.each([
    ["saída", SUBMIT, openForm, fill],
    ["transfer", TRANSFER, openTransfer, fillTransfer],
  ] as const)("asks in a %s opened again, also after another lost answer in it", async (_kind, submit, start, type) => {
    const world = serveTransactions();
    const info = vi.spyOn(notify, "info");
    const { unmount } = start();
    await type();
    await lose(world, submit);
    unmount();

    const { queryClient } = start();
    await type();
    await lose(world, submit);
    const read = vi.spyOn(queryClient, "invalidateQueries");
    await press(submit);
    await alertSays(ALREADY_SAVED);
    const keys = read.mock.calls.map(([filters]) => filters?.queryKey);
    expect(keys).toEqual(expect.arrayContaining([financeAccountKeys.all, transactionKeys.all]));
    expect(screen.getByRole("link", { name: "Ver lançamentos (abre em outra aba)" })).toBeInTheDocument();
    expect(info).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
    expect(world.saved.size).toBe(1);

    await press("Registrar outro");
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(world.saved.size).toBe(2);
  });

  it("asks when a first request was already saved, and keeps its key until 'Registrar outro'", async () => {
    const world = serveTransactions();
    openTransfer();
    await fillTransfer();
    world.resent = true;
    await press(TRANSFER);
    await alertSays(ALREADY_SAVED);
    world.resent = false;
    await press(TRANSFER);
    await waitFor(() => expect(world.sent).toHaveLength(2));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
    expect(world.saved.size).toBe(1);

    await press("Registrar outro");
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(world.saved.size).toBe(2);
  });

  it("forgets the lost answer once the next lançamento starts", async () => {
    const world = serveTransactions();
    openForm();
    await fill();
    await lose(world);
    await press("Registrar e adicionar outro");
    await screen.findByText(`${ALREADY_SAVED} Formulário limpo.`);

    await userEvent.type(screen.getByRole("textbox", { name: "Valor" }), "3800");
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Tarifa bancária");
    await choose("Categoria", "Energia");
    world.resent = true;
    await press(SUBMIT);
    await alertSays(ALREADY_SAVED);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("forgets the lost answer after 'Registrar outro'", async () => {
    const world = serveTransactions();
    openTransfer();
    await fillTransfer();
    await lose(world, TRANSFER);
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), " 2");
    await press(TRANSFER);
    await alertSays(REUSED);
    world.resent = true;
    await press("Registrar outro");
    await alertSays(ALREADY_SAVED);
    expect(router.push).not.toHaveBeenCalled();
  });

  it("keeps the key of a lost transfer when its accounts change", async () => {
    const world = serveTransactions();
    openTransfer();
    await fillTransfer();
    await lose(world, TRANSFER);
    await choose("Sai da conta", "Caixa");
    await choose("Entra na conta", "Sicredi Principal");
    await press(TRANSFER);

    await alertSays(REUSED);
    expect(world.saved.size).toBe(1);
  });

  it("keeps the key of a lost saída when it becomes a transfer", async () => {
    const world = serveTransactions();
    openForm();
    await fill();
    await lose(world);
    await userEvent.click(screen.getByRole("radio", { name: /Transferência/ }));
    await choose("Entra na conta", "Caixa");
    await press(TRANSFER);

    await alertSays(REUSED);
    expect(world.saved.size).toBe(1);
  });

  it("tells of a lost transfer in a toast after the member left", async () => {
    const world = serveTransactions();
    const error = vi.spyOn(notify, "error");
    let release: () => void = () => undefined;
    world.wait = new Promise<void>((resolve) => (release = resolve));
    world.answers = false;
    const { unmount } = openTransfer();
    await fillTransfer();
    await press(TRANSFER);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    unmount();
    release();

    await waitFor(() => expect(error).toHaveBeenCalledExactlyOnceWith(LOST));
  });

  it("starts a clean form when the company of the screen changes", async () => {
    serveTransactions();
    const page = (id: string) => (
      <NuqsTestingAdapter searchParams={URL_PARAMS}>
        <ActiveCompanyProvider
          value={{ company: aCompany({ id }), membership: { member_id: "m1", role: "owner", permissions: [] }, userId: "u1" }}
        >
          <TransactionFormPage />
        </ActiveCompanyProvider>
      </NuqsTestingAdapter>
    );
    const { rerender } = renderInCompany(page("c1"));
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Tarifa bancária");
    rerender(page("c2"));

    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("");
  });
});
