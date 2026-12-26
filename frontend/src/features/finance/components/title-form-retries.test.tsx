import { onlineManager } from "@tanstack/react-query";
import { act, configure, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { createQueryClient } from "@/lib/query-client";
import { aCompany, aPartner, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { expectTrailWithoutLink } from "@/test/register-retries";
import { renderInCompany, restrictedTo } from "@/test/render";

import { titleKeys } from "../api/keys";
import { INCOME_ID, PARTNER_ID, TITLE_ID, aCategory, aTitle } from "../test/factories";
import { serveCategories, servePartners } from "../test/helpers";
import { TitleCreatePage } from "./title-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const LOST =
  "Não recebemos a resposta do servidor. O registro pode ter sido salvo. Envie de novo: se já foi salvo, nada será duplicado.";
const ALREADY_SAVED = "Este registro já tinha sido salvo. Nada foi duplicado.";
const REUSED = "O registro anterior já foi salvo. Confira na lista antes de registrar outro.";
const REMOVED = "Este registro já tinha sido salvo e depois foi removido. Para registrar outra vez, toque em Registrar outro.";
const SUBMIT = "Registrar conta a pagar";

type Sent = { key: string | null; company: string | null };

function serveTitles() {
  servePartners([aPartner({ id: PARTNER_ID, name: "CPFL", types: ["customer"] })]);
  serveCategories([aCategory(), aCategory({ id: INCOME_ID, name: "Venda de grão", kind: "income" })]);
  const sent: Sent[] = [];
  const saved = new Map<string, string>();
  const world = { sent, saved, answers: true, resent: false };
  server.use(
    http.post("/titles", async ({ request, response }) => {
      const key = request.headers.get("Idempotency-Key");
      sent.push({ key, company: request.headers.get("X-Company-Id") });
      const body = JSON.stringify(await request.json());
      if (world.resent) saved.set(String(key), body);
      const earlier = saved.get(String(key));
      if (earlier === undefined) saved.set(String(key), body);
      if (!world.answers) return HttpResponse.error();
      if (earlier === undefined) return response(201).json({ data: aTitle() });
      if (earlier !== body) return response(422).json(errorBody("idempotency_key_reused", REUSED));
      return response(200).json({ data: aTitle() });
    }),
  );
  return world;
}

function open(kind: "payable" | "receivable" = "payable", membership?: ReturnType<typeof restrictedTo>) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={`?parceiro=${PARTNER_ID}`} hasMemory>
      <TitleCreatePage kind={kind} />
    </NuqsTestingAdapter>,
    {
      company: aCompany({ id: "c1" }),
      membership,
      userId: "u1",
      queryClient: createQueryClient({ onUnauthenticated: () => undefined }),
    },
  );
}

function inCompany(id: string) {
  return (
    <NuqsTestingAdapter searchParams={`?parceiro=${PARTNER_ID}`}>
      <ActiveCompanyProvider
        value={{ company: aCompany({ id }), membership: { member_id: "m1", role: "owner", permissions: [] }, userId: "u1" }}
      >
        <TitleCreatePage kind="payable" />
      </ActiveCompanyProvider>
    </NuqsTestingAdapter>
  );
}

function hangTitles(answer: () => Response = () => HttpResponse.error()) {
  let sent = 0;
  let drop: () => void = () => undefined;
  const waiting = new Promise<void>((resolve) => (drop = resolve));
  server.use(
    http.post("/titles", async ({ response }) => {
      sent += 1;
      await waiting;
      return response.untyped(answer());
    }),
  );
  return { sent: () => sent, drop: () => drop() };
}

async function fill(description = "Energia de setembro", partner = "Pagar a (opcional)", category = /^Energia/) {
  await waitFor(() => expect(screen.getByRole("combobox", { name: partner })).toHaveTextContent("CPFL"));
  await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), description);
  await userEvent.click(screen.getByRole("combobox", { name: "Categoria" }));
  await userEvent.click(await screen.findByRole("option", { name: category }));
  await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "184000");
}

const press = (name: string) => userEvent.click(screen.getAllByRole("button", { name })[0]);

async function loseAnswer(world: ReturnType<typeof serveTitles>) {
  world.answers = false;
  await press(SUBMIT);
  await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(LOST));
  world.answers = true;
}

describe("TitleCreatePage: sending again", () => {
  beforeEach(() => resetNavigation());
  afterEach(() => {
    onlineManager.setOnline(true);
    vi.restoreAllMocks();
  });

  it("says the answer was lost in a focused alert, keeps the form, and sends the same key again", async () => {
    const world = serveTitles();
    const info = vi.spyOn(notify, "info");
    const { queryClient } = open();
    await fill();
    await loseAnswer(world);

    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Energia de setembro");
    expect(screen.queryByRole("button", { name: "Registrar outro" })).not.toBeInTheDocument();

    await press(SUBMIT);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/financeiro/contas-a-pagar/${TITLE_ID}`));
    expect(info).toHaveBeenCalledWith(ALREADY_SAVED);
    expect(world.saved.size).toBe(1);
    expect(world.sent[0].key).toBeTruthy();
    expect(world.sent[1].key).toBe(world.sent[0].key);
    expect(queryClient.getQueryData(titleKeys.detail(TITLE_ID))).toBeUndefined();
    expect(window.sessionStorage).toHaveLength(0);
  });

  it("asks in a form opened again, and registers another only when asked", async () => {
    const world = serveTitles();
    const info = vi.spyOn(notify, "info");
    const first = open();
    await fill();
    await loseAnswer(world);
    first.unmount();

    open();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    await press("Registrar e cadastrar outra");
    await waitFor(() => expect(world.sent).toHaveLength(3));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
    expect(screen.getByRole("link", { name: "Ver contas a pagar (abre em outra aba)" })).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Energia de setembro");
    expect(info).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
    expect(world.saved.size).toBe(1);

    await press("Registrar outro");
    expect(await screen.findByText("Conta a pagar registrada. Formulário limpo.")).toBeInTheDocument();
    expect(world.saved.size).toBe(2);
  });

  it("asks in a form opened again also after another lost answer in it", async () => {
    const world = serveTitles();
    const info = vi.spyOn(notify, "info");
    const first = open();
    await fill();
    await loseAnswer(world);
    first.unmount();

    const { queryClient } = open();
    await fill();
    await loseAnswer(world);
    const read = vi.spyOn(queryClient, "invalidateQueries");
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    expect(read).toHaveBeenCalledWith({ queryKey: titleKeys.lists() });
    expect(info).not.toHaveBeenCalled();
    expect(router.push).not.toHaveBeenCalled();
    expect(world.saved.size).toBe(1);
  });

  it("asks when a first request was already saved, and keeps its key until 'Registrar outro'", async () => {
    const world = serveTitles();
    open();
    await fill();
    world.resent = true;
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    world.resent = false;
    await press(SUBMIT);
    await waitFor(() => expect(world.sent).toHaveLength(2));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
    expect(world.saved.size).toBe(1);

    await press("Registrar outro");
    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(world.saved.size).toBe(2);
  });

  it("forgets the lost answer once the next conta starts", async () => {
    const world = serveTitles();
    open();
    await fill();
    await loseAnswer(world);
    await press("Registrar e cadastrar outra");
    await screen.findByText(`${ALREADY_SAVED} Formulário limpo.`);

    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Energia de setembro");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "184000");
    world.resent = true;
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    expect(router.push).not.toHaveBeenCalled();
  });

  it("forgets the lost answer after 'Registrar outro'", async () => {
    const world = serveTitles();
    open();
    await fill();
    await loseAnswer(world);
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), " e outubro");
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(REUSED));
    world.resent = true;
    await press("Registrar outro");
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    expect(router.push).not.toHaveBeenCalled();
  });

  it("keeps the pending key of a conta a pagar apart from a conta a receber", async () => {
    const world = serveTitles();
    const payable = open();
    await fill();
    await loseAnswer(world);
    payable.unmount();

    const receivable = open("receivable");
    await fill("Venda no balcão", "Receber de", /^Venda de grão/);
    await press("Registrar conta a receber");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith(`/financeiro/contas-a-receber/${TITLE_ID}`));
    expect(world.sent[1].key).not.toBe(world.sent[0].key);
    receivable.unmount();

    open();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    expect(world.sent[2].key).toBe(world.sent[0].key);
    expect(world.saved.size).toBe(2);
  });

  it("keeps the key after an edit, offers the list, and registers as new only when asked", async () => {
    const world = serveTitles();
    const success = vi.spyOn(notify, "success");
    open();
    await fill();
    await loseAnswer(world);
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), " e outubro");
    await press(SUBMIT);

    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(REUSED));
    await waitFor(() => expect(screen.getByRole("alert")).toHaveFocus());
    expect(world.saved.size).toBe(1);
    expect(screen.getByRole("link", { name: "Ver contas a pagar (abre em outra aba)" })).toHaveAttribute(
      "href",
      "/financeiro/contas-a-pagar",
    );
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("Energia de setembro e outubro");

    await press("Registrar outro");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta a pagar registrada."));
    expect(world.sent[1].key).toBe(world.sent[0].key);
    expect(world.sent[2].key).not.toBe(world.sent[0].key);
    expect(world.saved.size).toBe(2);
  });

  it("offers no list to who can't open it", async () => {
    const world = serveTitles();
    world.resent = true;
    open("payable", restrictedTo("title:create", "partner:read", "category:read"));
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(ALREADY_SAVED));
    expect(screen.getByRole("button", { name: "Registrar outro" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /^Ver contas a pagar/ })).not.toBeInTheDocument();
  });

  it.each([
    ["after a success", "c1"],
    ["after a success when another tab changed the company", "c2"],
  ])("takes who can't read the list to the start page %s", async (_, company) => {
    serveTitles();
    const success = vi.spyOn(notify, "success");
    open("payable", restrictedTo("title:create", "partner:read", "category:read"));
    await fill();
    act(() => setActiveCompanyId(company));
    await press(SUBMIT);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
    expect(router.push).toHaveBeenCalledTimes(1);
    expect(success).toHaveBeenCalledWith("Conta a pagar registrada.");
  });

  it("takes who can't read the list to the start page from Cancelar", async () => {
    serveTitles();
    open("payable", restrictedTo("title:create", "partner:read", "category:read"));
    await press("Cancelar");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
    expectTrailWithoutLink("Contas a pagar");
  });

  it("keeps 'cadastrar outra' when registering as new", async () => {
    const world = serveTitles();
    open();
    await fill();
    await loseAnswer(world);
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), " e outubro");
    await press("Registrar e cadastrar outra");
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(REUSED));
    await press("Registrar outro");

    expect(await screen.findByText("Conta a pagar registrada. Formulário limpo.")).toBeInTheDocument();
    expect(router.push).not.toHaveBeenCalled();
  });

  it("says the record was removed and registers it as new", async () => {
    const world = serveTitles();
    const success = vi.spyOn(notify, "success");
    open();
    await fill();
    await loseAnswer(world);
    server.use(
      http.post(
        "/titles",
        ({ response }) => response(422).json(errorBody("idempotency_record_removed", REMOVED)),
        { once: true },
      ),
    );
    await press(SUBMIT);

    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(REMOVED));
    await press("Registrar outro");
    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta a pagar registrada."));
    expect(world.sent[1].key).not.toBe(world.sent[0].key);
  });

  it("uses a new key for each conta of 'cadastrar outra'", async () => {
    const world = serveTitles();
    open();
    await fill();
    await press("Registrar e cadastrar outra");
    await screen.findByText("Conta a pagar registrada. Formulário limpo.");
    await userEvent.type(screen.getByRole("textbox", { name: "Descrição" }), "Energia de setembro");
    await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "184000");
    await press(SUBMIT);

    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(world.saved.size).toBe(2);
  });

  it("says in the cleared form that the conta was already saved", async () => {
    const world = serveTitles();
    open();
    await fill();
    await loseAnswer(world);
    await press("Registrar e cadastrar outra");

    expect(await screen.findByText(`${ALREADY_SAVED} Formulário limpo.`)).toBeInTheDocument();
  });

  it("guard of the shared form: sends once on two clicks at the same moment", async () => {
    const world = serveTitles();
    open();
    await fill();
    const button = screen.getByRole("button", { name: SUBMIT });
    act(() => {
      button.click();
      button.click();
    });

    await waitFor(() => expect(router.push).toHaveBeenCalled());
    expect(world.sent).toHaveLength(1);
  });

  it("fails at once without connection and sends nothing when it returns", async () => {
    const world = serveTitles();
    open();
    await fill();
    act(() => onlineManager.setOnline(false));
    await loseAnswer(world);
    act(() => onlineManager.setOnline(true));
    await new Promise((resolve) => setTimeout(resolve, 100));

    expect(world.sent).toHaveLength(1);
  });

  it("sends to the company on the screen and goes to the list when another tab changed it meanwhile", async () => {
    const world = serveTitles();
    setActiveCompanyId("c1");
    let answer: () => void = () => undefined;
    const waiting = new Promise<void>((resolve) => (answer = resolve));
    server.use(
      http.post("/titles", async ({ request, response }) => {
        world.sent.push({ key: request.headers.get("Idempotency-Key"), company: request.headers.get("X-Company-Id") });
        await waiting;
        return response(201).json({ data: aTitle() });
      }),
    );
    open();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    act(() => setActiveCompanyId("c2"));
    answer();

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas-a-pagar"));
    expect(router.push).not.toHaveBeenCalledWith(`/financeiro/contas-a-pagar/${TITLE_ID}`);
    expect(world.sent[0].company).toBe("c1");
  });

  it("starts a clean form when the company of the screen changes, and tells of a lost answer in a toast", async () => {
    serveTitles();
    const hanging = hangTitles();
    const error = vi.spyOn(notify, "error");
    const { rerender } = renderInCompany(inCompany("c1"));
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(hanging.sent()).toBe(1));
    rerender(inCompany("c2"));
    expect(screen.getByRole("textbox", { name: "Descrição" })).toHaveValue("");
    hanging.drop();

    await waitFor(() => expect(error).toHaveBeenCalledExactlyOnceWith(LOST));
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
  });

  it("tells of a lost answer in a toast after the member left by the menu", async () => {
    serveTitles();
    const hanging = hangTitles();
    const error = vi.spyOn(notify, "error");
    const { unmount } = open();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(hanging.sent()).toBe(1));
    unmount();
    hanging.drop();

    await waitFor(() => expect(error).toHaveBeenCalledExactlyOnceWith(LOST));
  });

  it("tells of an earlier record in a toast after the member left by the menu", async () => {
    serveTitles();
    const hanging = hangTitles(() => Response.json(errorBody("idempotency_key_reused", REUSED), { status: 422 }));
    const error = vi.spyOn(notify, "error");
    const { unmount } = open();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(hanging.sent()).toBe(1));
    unmount();
    hanging.drop();

    await waitFor(() => expect(error).toHaveBeenCalledExactlyOnceWith(REUSED));
  });

  it.each([
    [409, "conflict", "A categoria foi removida."],
    [422, "invalid", "A descrição tem caracteres inválidos."],
    [403, "forbidden", "Você não tem permissão para esta ação."],
    [429, "too_many_requests", "Muitas tentativas. Aguarde um minuto."],
  ])("tells of a %s once, in a toast, after the member left", async (status, code, message) => {
    serveTitles();
    const hanging = hangTitles(() => Response.json(errorBody(code, message), { status }));
    const error = vi.spyOn(notify, "error");
    const { unmount } = open();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(hanging.sent()).toBe(1));
    unmount();
    hanging.drop();

    await waitFor(() => expect(error).toHaveBeenCalledExactlyOnceWith(message));
  });

  it("leaves the end of the session to the shell after the member left", async () => {
    serveTitles();
    const ended = Response.json(errorBody("unauthenticated", "Sua sessão terminou."), { status: 401 });
    const hanging = hangTitles(() => ended);
    const error = vi.spyOn(notify, "error");
    const { unmount, queryClient } = open();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(hanging.sent()).toBe(1));
    unmount();
    hanging.drop();

    await waitFor(() => expect(queryClient.getMutationCache().getAll()[0]?.state.status).toBe("error"));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(error).not.toHaveBeenCalled();
  });

  it("tells of a late success in a toast and stays where the member is", async () => {
    serveTitles();
    const hanging = hangTitles(() => Response.json({ data: aTitle() }, { status: 201 }));
    const success = vi.spyOn(notify, "success");
    const { unmount } = open();
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(hanging.sent()).toBe(1));
    unmount();
    hanging.drop();

    await waitFor(() => expect(success).toHaveBeenCalledWith("Conta a pagar registrada."));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(router.push).not.toHaveBeenCalled();
  });

  it("shows a lost answer only in the form while it is open, and reads the lists again", async () => {
    const world = serveTitles();
    const error = vi.spyOn(notify, "error");
    const { queryClient } = open();
    queryClient.setQueryData(titleKeys.lists(), []);
    await fill();
    await loseAnswer(world);

    expect(error).not.toHaveBeenCalled();
    expect(queryClient.getQueryState(titleKeys.lists())?.isInvalidated).toBe(true);
  });

  it("uses the company on the screen even when the stored one is already another", async () => {
    const world = serveTitles();
    open();
    await fill();
    setActiveCompanyId("c2");
    await press(SUBMIT);

    await waitFor(() => expect(world.sent).toHaveLength(1));
    expect(world.sent[0].company).toBe("c1");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/financeiro/contas-a-pagar"));
  });
});
