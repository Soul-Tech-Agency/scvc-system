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
import { renderInCompany } from "@/test/render";

import { ACCOUNT_ID, INCOME_ID, aCashBox, aCategory, aTransaction, anAccount } from "../test/factories";
import { renderPage, serveAccounts, serveCategories } from "../test/helpers";
import { TransactionFormPage } from "./transaction-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "A tentativa anterior já foi salva. Confira na lista antes de registrar outro.";
const SUBMIT = "Registrar saída";
const URL_PARAMS = `?tipo=saida&conta=${ACCOUNT_ID}`;

function serveTransactions() {
  serveAccounts([anAccount(), aCashBox()]);
  serveCategories([aCategory(), aCategory({ id: INCOME_ID, name: "Outras receitas", kind: "income" })]);
  const world = {
    answers: true,
    sent: [] as string[],
    saved: new Map<string, string>(),
    wait: Promise.resolve(),
  };
  server.use(
    http.post("/transactions", async ({ request, response }) => {
      const key = String(request.headers.get("Idempotency-Key"));
      const body = await request.text();
      world.sent.push(key);
      await world.wait;
      const earlier = world.saved.get(key);
      if (earlier === undefined) world.saved.set(key, body);
      if (!world.answers) return HttpResponse.error();
      if (earlier === undefined) return response(201).json({ data: aTransaction() });
      if (earlier !== body) return response(422).json(errorBody("idempotency_key_reused", REUSED));
      return response(200).json({ data: aTransaction() });
    }),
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
const openForm = () => renderPage(<TransactionFormPage />, { searchParams: URL_PARAMS });

async function lose(world: ReturnType<typeof serveTransactions>) {
  world.answers = false;
  await press(SUBMIT);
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

    await press("Registrar como novo");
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

    await press("Registrar como novo");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Entrada registrada."));
    expect(world.saved.size).toBe(2);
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
