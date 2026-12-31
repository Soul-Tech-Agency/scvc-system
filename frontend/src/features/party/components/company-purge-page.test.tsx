import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter, type OnUrlUpdateFunction } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import type { Company } from "@/lib/account/queries";
import { notify } from "@/lib/notify";
import type { CompanyPurgeRequest } from "@/lib/records/company-purge";
import { aCompany, aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany, renderWithProviders, restrictedTo } from "@/test/render";

import {
  ActiveCompanyPurgePage,
  POLL_INTERVAL_MS,
  POLL_TRIES,
  RemovedCompanyPurgePage,
} from "./company-purge-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const ACTIVE = aCompany({ id: "c1" });
const GRAIN_ARCHIVE =
  "Planilhas (CSV) da companhia, do estoque, da balança, do financeiro, do fiscal e da auditoria, e o XML e o PDF de cada nota fiscal. Vão também o e-mail e o celular dos membros.";
const FARM_ARCHIVE =
  "Planilhas (CSV) da companhia, do estoque, do financeiro, do fiscal e da auditoria, e o XML e o PDF de cada nota fiscal. Vão também o e-mail e o celular dos membros.";
const SCHEDULED = {
  status: "scheduled" as const,
  purge_at: "2026-10-17T17:30:00Z",
  requested_by: "01960000-0000-7000-8000-000000000001",
  requested_by_name: "Lauro Tavares",
};
const OWNER: ActiveCompany["membership"] = {
  member_id: "01960000-0000-7000-8000-0000000000a1",
  role: "owner",
  permissions: [],
};

function aRequest(overrides: Partial<CompanyPurgeRequest> = {}): CompanyPurgeRequest {
  return {
    id: "p1",
    company_id: "c1",
    requested_by: "01960000-0000-7000-8000-000000000001",
    channel: "whatsapp",
    status: "awaiting_code",
    purge_at: null,
    canceled_by: null,
    created_at: "2026-10-16T17:30:00Z",
    ...overrides,
  };
}

type Server = {
  company: Company;
  requests: unknown[];
  confirmations: unknown[];
  reads: number;
};

function serveActive({
  company = ACTIVE,
  me = aUser(),
  scheduleOnConfirm = true,
}: { company?: Company; me?: ReturnType<typeof aUser>; scheduleOnConfirm?: boolean } = {}) {
  const state: Server = { company, requests: [], confirmations: [], reads: 0 };
  let next = 0;
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: me })),
    http.get("/company", ({ response }) => {
      state.reads += 1;
      return response(200).json({ data: state.company });
    }),
    http.post("/company/purge", async ({ request, response }) => {
      const body = await request.json();
      state.requests.push(body);
      next += 1;
      return response(202).json({ data: aRequest({ id: `p${next}`, channel: body.channel }) });
    }),
    http.post("/auth/company-purge-confirmations", async ({ request, response }) => {
      const body = await request.json();
      state.confirmations.push(body);
      if (scheduleOnConfirm) state.company = { ...state.company, purge: SCHEDULED };
      return response(200).json({ data: { purge_request_id: body.purge_request_id } });
    }),
    http.post("/company/purge/cancel", ({ response }) => {
      state.company = { ...state.company, purge: null };
      return response(200).json({ data: aRequest({ status: "canceled", canceled_by: "u1" }) });
    }),
  );
  return state;
}

function renderActive({
  membership = OWNER,
  searchParams = "",
  onUrlUpdate,
}: {
  membership?: ActiveCompany["membership"];
  searchParams?: string;
  onUrlUpdate?: OnUrlUpdateFunction;
} = {}) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} onUrlUpdate={onUrlUpdate} hasMemory>
      <ActiveCompanyPurgePage />
    </NuqsTestingAdapter>,
    { company: ACTIVE, membership },
  );
}

const codeInput = () => screen.getByRole("textbox", { name: "Código de 6 dígitos" });
const whatsapp = () => screen.getByRole("radio", { name: "WhatsApp" });
const email = () => screen.getByRole("radio", { name: "E-mail" });

function setupUser() {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  return userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
}

describe("ActiveCompanyPurgePage, step 1", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  it("explains what happens and offers the owner's own contacts, masked, WhatsApp first", async () => {
    serveActive();
    renderActive();

    expect(screen.getByRole("heading", { level: 1, name: "Apagar a companhia" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Carregando…");
    expect(await screen.findByText("Apagar é definitivo.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Depois do prazo, os dados saem do SCVC Sistemas. A única cópia fica no arquivo .zip que você vai baixar.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("Cerealista Boa Safra · CNPJ 11.222.333/0001-81")).toBeInTheDocument();
    const steps = within(screen.getByRole("region", { name: "Como funciona" })).getAllByRole("listitem");
    expect(steps.map((step) => step.textContent)).toEqual([
      "Você confirma o pedido com um código que enviamos para você.",
      "Por 24 horas a companhia funciona como sempre. Todos os membros veem um aviso, e qualquer dono pode cancelar.",
      "Passadas as 24 horas, ninguém mais abre a companhia e as chaves de integração deixam de funcionar.",
      "Reunimos os dados num arquivo .zip e só então apagamos tudo.",
      "Você baixa o arquivo aqui, com a sua conta, por 30 dias. Depois ele é apagado.",
    ]);
    expect(screen.getByRole("heading", { level: 2, name: "O que vai no arquivo" })).toBeInTheDocument();
    expect(screen.getByText(GRAIN_ARCHIVE)).toBeInTheDocument();
    expect(
      screen.getByText("Guarde os XMLs das notas por 5 anos: é uma obrigação legal da empresa."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Todos os donos da companhia poderão baixar o arquivo por 30 dias."),
    ).toBeInTheDocument();
    expect(screen.getByRole("group", { name: "Onde você quer receber o código?" })).toBeInTheDocument();
    expect(whatsapp()).toBeChecked();
    expect(whatsapp()).toHaveAccessibleDescription("(14) •••••-1111");
    expect(email()).toHaveAccessibleDescription("l•••@fazenda.com.br");
    await waitFor(() => expect(whatsapp()).toHaveFocus());
    expect(screen.getByRole("link", { name: "Cancelar" })).toHaveAttribute("href", "/companhia");
  });

  it("leaves the weighing out of the file of a farm", async () => {
    serveActive({ company: aCompany({ id: "c1", kind: "farm" }) });
    renderActive();

    expect(await screen.findByText(FARM_ARCHIVE)).toBeInTheDocument();
    expect(screen.queryByText(/da balança/)).not.toBeInTheDocument();
  });

  it("offers only the e-mail when the account has no celular", async () => {
    serveActive({ me: aUser({ phone: "" }) });
    renderActive();

    expect(await screen.findByRole("radio", { name: "E-mail" })).toBeChecked();
    expect(screen.queryByRole("radio", { name: "WhatsApp" })).not.toBeInTheDocument();
  });

  it("sends the code by WhatsApp to an owner without e-mail, with no choice and no other place", async () => {
    const state = serveActive({ me: aUser({ email: null }) });
    renderActive();

    expect(
      await screen.findByText("O código vai por WhatsApp para (14) •••••-1111. Você não tem e-mail cadastrado."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("heading", { level: 2, name: "Confirme o pedido" })).toBeInTheDocument();
    expect(state.requests).toEqual([{ channel: "whatsapp" }]);
    expect(screen.getByText(/^Enviamos um código de 6 dígitos por WhatsApp para \(14\) •••••-1111\./)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Receber em outro lugar" })).not.toBeInTheDocument();
  });

  it("shows the refusal of the e-mail channel in the step's alert and reads the profile again", async () => {
    const message = "Você não tem e-mail cadastrado. Receba o código pelo WhatsApp.";
    serveActive();
    let reads = 0;
    server.use(
      http.get("/me", ({ response }) => {
        reads += 1;
        return response(200).json({ data: reads > 1 ? aUser({ email: null }) : aUser() });
      }),
      http.post("/company/purge", ({ response }) =>
        response(422).json(errorBody("invalid", message, "channel")),
      ),
    );
    renderActive();

    await userEvent.click(await screen.findByRole("radio", { name: "E-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(await screen.findByText(/Você não tem e-mail cadastrado\.$/)).toBeInTheDocument();
  });

  it("asks by WhatsApp on the next try, once the refused profile shows no e-mail", async () => {
    const message = "Você não tem e-mail cadastrado. Receba o código pelo WhatsApp.";
    serveActive();
    let reads = 0;
    const channels: string[] = [];
    server.use(
      http.get("/me", ({ response }) => {
        reads += 1;
        return response(200).json({ data: reads > 1 ? aUser({ email: null }) : aUser() });
      }),
      http.post("/company/purge", async ({ request, response }) => {
        const body = await request.json();
        channels.push(body.channel);
        if (body.channel === "email") return response(422).json(errorBody("invalid", message, "channel"));
        return response(202).json({ data: aRequest({ channel: body.channel }) });
      }),
    );
    renderActive();

    await userEvent.click(await screen.findByRole("radio", { name: "E-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
    await screen.findByText(/Você não tem e-mail cadastrado\.$/);
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    await waitFor(() => expect(channels).toEqual(["email", "whatsapp"]));
  });

  it("shows no permission to a member who is not an owner", async () => {
    serveActive();
    renderActive({ membership: restrictedTo("company:update") });

    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Receber código" })).not.toBeInTheDocument();
  });

  it("asks for the code by e-mail and opens the code step with the request in the URL", async () => {
    const state = serveActive();
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    renderActive({ onUrlUpdate });

    await userEvent.click(await screen.findByRole("radio", { name: "E-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("heading", { level: 2, name: "Confirme o pedido" })).toBeInTheDocument();
    expect(state.requests).toEqual([{ channel: "email" }]);
    expect(
      screen.getByText(
        "Enviamos um código de 6 dígitos para l•••@fazenda.com.br. O código vale por 10 minutos. Depois de confirmado, você e os outros donos têm 24 horas para cancelar.",
      ),
    ).toBeInTheDocument();
    await waitFor(() => expect(codeInput()).toHaveFocus());
    expect(screen.getByText(/^Pedir novo código em/, { selector: "[aria-hidden=true]" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Confirmar pedido" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", "/companhia");
    const url = onUrlUpdate.mock.calls.at(-1)?.[0].searchParams;
    expect(url?.get("pedido")).toBe("p1");
    expect(url?.get("canal")).toBe("email");
    await waitFor(() => expect(screen.getByText("Passo 2 de 2: confirme o pedido")).toBeInTheDocument());
  });

  it("shows the rate limit of the request in the step's alert", async () => {
    serveActive();
    server.use(
      http.post("/company/purge", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderActive();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");
    expect(screen.queryByRole("heading", { name: "Confirme o pedido" })).not.toBeInTheDocument();
  });

  it("says in the step's alert, not in a toast, that the person already asked 3 times in 24 hours", async () => {
    const refusal =
      "Cada pessoa pede para apagar companhias no máximo 3 vezes em 24 horas. Tente de novo amanhã.";
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveActive();
    server.use(
      http.post("/company/purge", ({ response }) =>
        response(429).json(errorBody("company_purge_day_limit", refusal)),
      ),
    );
    renderActive();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(refusal);
    expect(toast).not.toHaveBeenCalled();
    expect(screen.queryByRole("heading", { name: "Confirme o pedido" })).not.toBeInTheDocument();
    toast.mockRestore();
  });

  it("keeps a network failure on the request in the step's alert", async () => {
    serveActive();
    server.use(http.post("/company/purge", () => HttpResponse.error()));
    renderActive();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
  });

  it("shows a 403 on the request in a toast", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveActive();
    server.use(
      http.post("/company/purge", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderActive();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    await waitFor(() => expect(toast).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    toast.mockRestore();
  });

  it("shows the request another owner made first, with the API's message", async () => {
    const state = serveActive();
    server.use(
      http.post("/company/purge", ({ response }) => {
        state.company = { ...state.company, purge: SCHEDULED };
        return response(422).json(
          errorBody("purge_already_scheduled", "Já existe um pedido para apagar esta companhia."),
        );
      }),
    );
    renderActive();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    expect(await screen.findByText("Já existe um pedido para apagar esta companhia.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Pedido registrado" })).toBeInTheDocument();
    expect(
      screen.getByText("A companhia será apagada em 17/10/2026 às 14:30."),
    ).toBeInTheDocument();
  });
});

describe("ActiveCompanyPurgePage, step 2", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    vi.useRealTimers();
  });

  it("stays on the code step after a reload, with the channel of the URL", async () => {
    serveActive();
    renderActive({ searchParams: "?pedido=p7&canal=whatsapp" });

    expect(await screen.findByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Enviamos um código de 6 dígitos por WhatsApp para (14) •••••-1111. O código vale por 10 minutos. Depois de confirmado, você e os outros donos têm 24 horas para cancelar.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Pedir novo código" })).toBeInTheDocument();
  });

  it("clears a wrong code and shows the message under the field", async () => {
    serveActive();
    server.use(
      http.post("/auth/company-purge-confirmations", ({ response }) =>
        response(422).json(
          errorBody("invalid_code", "Código incorreto ou vencido. Confira os números ou peça um novo código."),
        ),
      ),
    );
    renderActive({ searchParams: "?pedido=p1&canal=whatsapp" });

    await userEvent.type(await screen.findByRole("textbox", { name: "Código de 6 dígitos" }), "111111");

    await waitFor(() =>
      expect(codeInput()).toHaveAccessibleDescription(
        expect.stringContaining("Código incorreto ou vencido. Confira os números ou peça um novo código."),
      ),
    );
    expect(codeInput()).toHaveValue("");
    await waitFor(() => expect(codeInput()).toHaveFocus());
  });

  it("says that a slow check goes on, and why the refusal took long", async () => {
    const user = setupUser();
    const answer = Promise.withResolvers<void>();
    let received = false;
    serveActive();
    server.use(
      http.post("/auth/company-purge-confirmations", async ({ response }) => {
        received = true;
        await answer.promise;
        return response(422).json(
          errorBody("invalid_code", "Código incorreto ou vencido. Confira os números ou peça um novo código."),
        );
      }),
    );
    renderActive({ searchParams: "?pedido=p1&canal=whatsapp" });

    await user.type(await screen.findByRole("textbox", { name: "Código de 6 dígitos" }), "111111");
    await waitFor(() => expect(received).toBe(true));
    await act(() => vi.advanceTimersByTimeAsync(100));
    await act(() => vi.advanceTimersByTimeAsync(10_000));
    expect(codeInput()).toHaveAccessibleDescription(
      "Conferindo o código. Isso pode levar até 30 segundos.",
    );
    answer.resolve();

    await waitFor(() =>
      expect(codeInput()).toHaveAccessibleDescription(
        expect.stringContaining("A resposta demora quando há muitas tentativas com código errado."),
      ),
    );
    await waitFor(() => expect(codeInput()).toHaveFocus());
  });

  it("keeps too many attempts (429) in the step's alert, not in a toast", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    serveActive();
    server.use(
      http.post("/auth/company-purge-confirmations", ({ response }) =>
        response(429).json(
          errorBody("too_many_attempts", "Muitas tentativas. Tente de novo mais tarde."),
        ),
      ),
    );
    renderActive({ searchParams: "?pedido=p1&canal=whatsapp" });

    await userEvent.type(await screen.findByRole("textbox", { name: "Código de 6 dígitos" }), "012345");

    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Tente de novo mais tarde.");
    expect(toast).not.toHaveBeenCalled();
    toast.mockRestore();
  });

  it("asks a new code with the same channel and puts the new request in the URL", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const state = serveActive();
    const onUrlUpdate = vi.fn<OnUrlUpdateFunction>();
    renderActive({ searchParams: "?pedido=p0&canal=whatsapp", onUrlUpdate });

    await userEvent.click(await screen.findByRole("button", { name: "Pedir novo código" }));

    await waitFor(() =>
      expect(success).toHaveBeenCalledWith(
        "Pedimos um novo código. Ele pode levar alguns instantes para chegar.",
      ),
    );
    expect(state.requests).toEqual([{ channel: "whatsapp" }]);
    expect(onUrlUpdate.mock.calls.at(-1)?.[0].searchParams.get("pedido")).toBe("p1");
    expect(
      screen.getByText("Por segurança, enviamos no máximo 5 códigos por hora para o mesmo contato e 20 por dia no mesmo aparelho ou na mesma internet."),
    ).toBeInTheDocument();
    success.mockRestore();
  });

  it("goes back to the choice, keeping it, with the focus on it", async () => {
    serveActive();
    renderActive();

    await userEvent.click(await screen.findByRole("radio", { name: "E-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));
    await userEvent.click(await screen.findByRole("button", { name: "Receber em outro lugar" }));

    expect(await screen.findByRole("radio", { name: "E-mail" })).toBeChecked();
    await waitFor(() => expect(email()).toHaveFocus());
  });

  it("does not announce the second step after going back to the choice", async () => {
    const user = setupUser();
    serveActive();
    renderActive();

    await user.click(await screen.findByRole("radio", { name: "E-mail" }));
    await user.click(screen.getByRole("button", { name: "Receber código" }));
    await user.click(await screen.findByRole("button", { name: "Receber em outro lugar" }));
    await screen.findByRole("radio", { name: "E-mail" });
    act(() => void vi.advanceTimersByTime(1_000));

    expect(screen.queryByText("Passo 2 de 2: confirme o pedido")).not.toBeInTheDocument();
  });

  it("registers the request: waits for the date, then shows it with a toast", async () => {
    const user = setupUser();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const state = serveActive();
    renderActive({ searchParams: "?pedido=p1&canal=whatsapp" });

    await user.type(await screen.findByRole("textbox", { name: "Código de 6 dígitos" }), "012345");

    expect(await screen.findByText("Código confirmado. Estamos registrando o pedido.")).toBeInTheDocument();
    expect(state.confirmations).toEqual([{ purge_request_id: "p1", code: "012345" }]);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS);
    });

    const heading = await screen.findByRole("heading", { level: 2, name: "Pedido registrado" });
    expect(success).toHaveBeenCalledWith(
      "Pedido registrado. A companhia será apagada em 17/10/2026 às 14:30.",
    );
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.getByText("Pedido por Lauro Tavares.")).toBeInTheDocument();
    expect(screen.queryByText("Código confirmado. Estamos registrando o pedido.")).not.toBeInTheDocument();
    success.mockRestore();
  });

  it("says the request has not appeared after ten reads, and lets the person read again or ask again", async () => {
    const user = setupUser();
    const state = serveActive({ scheduleOnConfirm: false });
    renderActive({ searchParams: "?pedido=p1&canal=whatsapp" });

    await user.type(await screen.findByRole("textbox", { name: "Código de 6 dígitos" }), "012345");
    await screen.findByText("Código confirmado. Estamos registrando o pedido.");
    const before = state.reads;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS * POLL_TRIES);
    });

    expect(await screen.findByText("O pedido ainda não apareceu")).toBeInTheDocument();
    expect(state.reads - before).toBe(POLL_TRIES);
    expect(
      screen.getByText(
        "Confirmamos o código, mas a companhia ainda não mostra a data. Pode ser só uma demora. Se não aparecer, peça de novo.",
      ),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(state.reads - before).toBe(POLL_TRIES + 1));
    await user.click(screen.getByRole("button", { name: "Pedir de novo" }));

    expect(await screen.findByRole("button", { name: "Receber código" })).toBeInTheDocument();
  });
});

describe("ActiveCompanyPurgePage, scheduled", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  it("shows the request to any owner, leaving out who asked when that user is gone", async () => {
    serveActive({ company: { ...ACTIVE, purge: { ...SCHEDULED, requested_by_name: null } } });
    renderActive();

    expect(await screen.findByRole("heading", { name: "Pedido registrado" })).toBeInTheDocument();
    expect(screen.getByText("A companhia será apagada em 17/10/2026 às 14:30.")).toBeInTheDocument();
    expect(screen.queryByText(/Pedido por/)).not.toBeInTheDocument();
    expect(
      screen.getByText(
        "Até lá, a companhia funciona como sempre, e o que for registrado também vai no arquivo. Qualquer dono pode cancelar o pedido. Depois do prazo, o pedido não pode mais ser cancelado.",
      ),
    ).toBeInTheDocument();
  });

  it("cancels the request and returns to step 1, with the focus on the page heading", async () => {
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    serveActive({ company: { ...ACTIVE, purge: SCHEDULED } });
    renderActive();

    await userEvent.click(await screen.findByRole("button", { name: "Cancelar o pedido" }));
    const dialog = screen.getByRole("alertdialog", { name: "Cancelar o pedido para apagar a companhia?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar pedido" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Pedido cancelado."));
    expect(await screen.findByRole("button", { name: "Receber código" })).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1, name: "Apagar a companhia" })).toHaveFocus(),
    );
    success.mockRestore();
  });
});

const REMOVED = aCompany({
  id: "c9",
  name: "Fazenda Antiga",
  kind: "farm",
  document: "52998224725",
  deleted_at: "2026-10-10T12:00:00Z",
});

function serveRemoved(company: Company | null = REMOVED) {
  const requests: { id: string; body: unknown }[] = [];
  server.use(
    http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
    http.get("/companies", ({ response }) =>
      response(200).json({
        data: company ? [company] : [],
        meta: { page: 1, per_page: 100, total: company ? 1 : 0 },
      }),
    ),
    http.post("/companies/{id}/purge", async ({ params, request, response }) => {
      requests.push({ id: params.id, body: await request.json() });
      return response(202).json({ data: aRequest({ company_id: params.id }) });
    }),
  );
  return requests;
}

function renderRemoved(id = "c9") {
  return renderWithProviders(
    <NuqsTestingAdapter hasMemory>
      <RemovedCompanyPurgePage id={id} />
    </NuqsTestingAdapter>,
  );
}

describe("RemovedCompanyPurgePage", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  it("explains the purge of a removed company and asks it by the company's id", async () => {
    const requests = serveRemoved();
    renderRemoved();

    expect(
      await screen.findByRole("heading", { level: 1, name: "Apagar os dados de Fazenda Antiga" }),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Esta companhia já foi removida e ninguém a abre mais. Apagar os dados é definitivo: a única cópia fica no arquivo .zip que você vai baixar.",
      ),
    ).toBeInTheDocument();
    const steps = within(screen.getByRole("region", { name: "Como funciona" })).getAllByRole("listitem");
    expect(steps.map((step) => step.textContent)).toEqual([
      "Você confirma o pedido com um código que enviamos para você.",
      "Passadas as 24 horas, reunimos os dados. Como a companhia já está fora de uso, não há aviso para os membros; qualquer dono pode cancelar em Companhias removidas.",
      "Reunimos os dados num arquivo .zip e só então apagamos tudo.",
      "Você baixa o arquivo aqui, com a sua conta, por 30 dias. Depois ele é apagado.",
    ]);
    expect(screen.queryByText(/chaves de integração deixam/)).not.toBeInTheDocument();
    expect(screen.getByText(FARM_ARCHIVE)).toBeInTheDocument();
    expect(screen.queryByText(/da balança/)).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Cancelar" })).toHaveAttribute("href", "/companhias/removidas");
    await waitFor(() => expect(document.title).toBe("Apagar os dados de Fazenda Antiga · SCVC Sistemas"));

    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
    expect(requests).toEqual([{ id: "c9", body: { channel: "whatsapp" } }]);
  });

  it("says a scheduled removed company stays removed until then", async () => {
    serveRemoved({ ...REMOVED, purge: SCHEDULED });
    renderRemoved();

    expect(await screen.findByRole("heading", { name: "Pedido registrado" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Até lá, nada muda: a companhia continua removida, com os dados guardados. Qualquer dono pode cancelar o pedido. Depois do prazo, o pedido não pode mais ser cancelado.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/a companhia funciona como sempre/)).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cancelar o pedido" })).toBeInTheDocument();
  });

  it("shows the file being prepared, with the link to the exported data, and no cancel", async () => {
    serveRemoved({ ...REMOVED, purge: { ...SCHEDULED, status: "exporting" } });
    renderRemoved();

    expect(await screen.findByText("Preparando o arquivo")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Dados exportados" })).toHaveAttribute(
      "href",
      "/companhias/exportacoes",
    );
    expect(screen.queryByRole("button", { name: "Cancelar o pedido" })).not.toBeInTheDocument();
  });

  it("shows not found when the company is not among the user's removed ones", async () => {
    serveRemoved(null);
    renderRemoved();

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para companhias removidas" })).toHaveAttribute(
      "href",
      "/companhias/removidas",
    );
  });

  it("shows not found when the removed company is gone at the request", async () => {
    serveRemoved();
    server.use(
      http.post("/companies/{id}/purge", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderRemoved();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
  });

  it("shows the API's message and a retry when the list fails", async () => {
    server.use(
      http.get("/me", ({ response }) => response(200).json({ data: aUser() })),
      http.get("/companies", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderRemoved();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
  });
});
