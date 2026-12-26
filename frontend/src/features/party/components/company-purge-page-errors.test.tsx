import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { ActiveCompany } from "@/lib/account/active-company-context";
import { notify } from "@/lib/notify";
import { aCompany, aUser, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { servePurgeApi } from "@/test/msw/party-purge";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import {
  OWNER_MEMBERSHIP,
  SCHEDULED_AT_TEXT,
  aRemovedCompany,
  aScheduledPurge,
} from "@/test/party-factories";
import { renderInCompany, renderWithProviders } from "@/test/render";

import {
  ActiveCompanyPurgePage,
  POLL_INTERVAL_MS,
  RemovedCompanyPurgePage,
} from "./company-purge-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

configure({ asyncUtilTimeout: 5_000 });

const ACTIVE = aCompany({ id: "c1" });

function renderActive(searchParams = "", membership: ActiveCompany["membership"] = OWNER_MEMBERSHIP) {
  return renderInCompany(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      <ActiveCompanyPurgePage />
    </NuqsTestingAdapter>,
    { company: ACTIVE, membership },
  );
}

function renderRemoved(id = "c9", searchParams = "") {
  return renderWithProviders(
    <NuqsTestingAdapter searchParams={searchParams} hasMemory>
      <RemovedCompanyPurgePage id={id} />
    </NuqsTestingAdapter>,
  );
}

const codeInput = () => screen.getByRole("textbox", { name: "Código de 6 dígitos" });
const findCodeInput = () => screen.findByRole("textbox", { name: "Código de 6 dígitos" });

function setupUser() {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  return userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
}

function deferred() {
  let release: () => void = () => undefined;
  const gate = new Promise<void>((resolve) => {
    release = resolve;
  });
  return { gate, release };
}

describe("ActiveCompanyPurgePage, reading the company", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  it("shows the API's message with a retry when the company fails to load", async () => {
    let fail = true;
    servePurgeApi();
    server.use(
      http.get("/company", ({ response }) =>
        fail
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: ACTIVE }),
      ),
    );
    renderActive();

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 1, name: "Apagar a companhia" })).toBeInTheDocument();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("button", { name: "Receber código" })).toBeInTheDocument();
  });

  it("shows no permission when the company answers 403", async () => {
    servePurgeApi();
    server.use(
      http.get("/company", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderActive();

    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Receber código" })).not.toBeInTheDocument();
  });

  it("shows not found, with the way back to the company, when the company answers 404", async () => {
    servePurgeApi();
    server.use(
      http.get("/company", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderActive();

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para a companhia" })).toHaveAttribute(
      "href",
      "/companhia",
    );
  });

  it("shows the trail back to the company data, then the page", async () => {
    servePurgeApi();
    renderActive();

    const trail = await screen.findByRole("navigation", { name: "Trilha de navegação" });
    expect(within(trail).getByRole("link", { name: "Dados da companhia" })).toHaveAttribute(
      "href",
      "/companhia",
    );
    expect(within(trail).getByText("Apagar a companhia")).toHaveAttribute("aria-current", "page");
  });
});

describe("ActiveCompanyPurgePage, the code step failing", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    vi.useRealTimers();
  });

  it("keeps the typed code and says so when the connection fails, then confirms on the next try", async () => {
    const state = servePurgeApi();
    let fail = true;
    server.use(
      http.post("/auth/company-purge-confirmations", ({ response }) => {
        if (fail) return HttpResponse.error();
        return response(200).json({ data: { purge_request_id: "p1" } });
      }),
    );
    renderActive("?pedido=p1&canal=whatsapp");

    await userEvent.type(await findCodeInput(), "012345");

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "Sem conexão com o servidor. Confira a internet e tente de novo.",
    );
    expect(codeInput()).toHaveValue("012345");
    expect(state.confirmations).toEqual([]);

    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Confirmar pedido" }));

    expect(await screen.findByText("Código confirmado. Estamos registrando o pedido.")).toBeInTheDocument();
  });

  it("keeps the rate limit of the confirmation in the step's alert", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePurgeApi();
    server.use(
      http.post("/auth/company-purge-confirmations", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderActive("?pedido=p1&canal=whatsapp");

    await userEvent.type(await findCodeInput(), "012345");

    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");
    expect(codeInput()).toHaveValue("012345");
    expect(toast).not.toHaveBeenCalled();
    toast.mockRestore();
  });

  it("shows the API's message in a toast, keeping the code, when the server fails", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePurgeApi();
    server.use(
      http.post("/auth/company-purge-confirmations", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderActive("?pedido=p1&canal=whatsapp");

    await userEvent.type(await findCodeInput(), "012345");

    await waitFor(() => expect(toast).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(codeInput()).toHaveValue("012345");
    expect(screen.getByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
    toast.mockRestore();
  });

  it("shows the API's message in a toast when the origin is refused", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePurgeApi();
    server.use(
      http.post("/auth/company-purge-confirmations", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderActive("?pedido=p1&canal=whatsapp");

    await userEvent.type(await findCodeInput(), "012345");

    await waitFor(() => expect(toast).toHaveBeenCalledWith("Você não tem permissão para esta ação."));
    toast.mockRestore();
  });

  it("asks for the six digits when the button is pressed with fewer", async () => {
    const state = servePurgeApi();
    renderActive("?pedido=p1&canal=whatsapp");

    await userEvent.type(await findCodeInput(), "123");
    await userEvent.click(screen.getByRole("button", { name: "Confirmar pedido" }));

    expect(await screen.findByText("Digite os 6 números do código.")).toBeInTheDocument();
    expect(state.confirmations).toEqual([]);
  });

  it("disables the slots and says it is confirming while the code is checked", async () => {
    servePurgeApi();
    const { gate, release } = deferred();
    server.use(
      http.post("/auth/company-purge-confirmations", async ({ response }) => {
        await gate;
        return response(200).json({ data: { purge_request_id: "p1" } });
      }),
    );
    renderActive("?pedido=p1&canal=whatsapp");

    await userEvent.type(await findCodeInput(), "012345");

    expect(await screen.findByRole("button", { name: "Confirmando…" })).toBeDisabled();
    expect(codeInput()).toBeDisabled();
    release();
    expect(await screen.findByText("Código confirmado. Estamos registrando o pedido.")).toBeInTheDocument();
  });

  it("adds the warning about five errors after the third wrong code in a row", async () => {
    servePurgeApi();
    server.use(
      http.post("/auth/company-purge-confirmations", ({ response }) =>
        response(422).json(
          errorBody("invalid_code", "Código incorreto ou vencido. Confira os números ou peça um novo código."),
        ),
      ),
    );
    renderActive("?pedido=p1&canal=whatsapp");
    const warning = "Depois de 5 erros o código deixa de valer. Peça um novo código.";

    for (let attempt = 1; attempt <= 3; attempt += 1) {
      await userEvent.type(await findCodeInput(), "111111");
      await waitFor(() => expect(codeInput()).toHaveValue(""));
      await waitFor(() => expect(codeInput()).toHaveFocus());
      if (attempt < 3) expect(screen.queryByText(warning)).not.toBeInTheDocument();
    }

    await waitFor(() =>
      expect(codeInput()).toHaveAccessibleDescription(expect.stringContaining(warning)),
    );
  });

  it("counts down before a new code can be asked, then offers the button", async () => {
    const user = setupUser();
    servePurgeApi();
    renderActive();

    await user.click(await screen.findByRole("button", { name: "Receber código" }));
    await screen.findByRole("heading", { name: "Confirme o pedido" });

    expect(screen.getByText("Pedir novo código em 1:00", { selector: "[aria-hidden=true]" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Pedir novo código" })).not.toBeInTheDocument();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000);
    });
    expect(screen.getByText("Pedir novo código em 0:45", { selector: "[aria-hidden=true]" })).toBeInTheDocument();
    expect(screen.getByText("Pedir novo código em 0:50", { selector: ".sr-only" })).toBeInTheDocument();

    await act(async () => {
      await vi.advanceTimersByTimeAsync(46_000);
    });
    expect(await screen.findByRole("button", { name: "Pedir novo código" })).toBeInTheDocument();
    expect(screen.getByText("Você já pode pedir um novo código.")).toBeInTheDocument();
  });

  it("keeps the rate limit of a new code in the step's alert", async () => {
    servePurgeApi();
    server.use(
      http.post("/company/purge", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderActive("?pedido=p0&canal=whatsapp");

    await userEvent.click(await screen.findByRole("button", { name: "Pedir novo código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");
    expect(screen.getByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
  });

  it("shows the request another owner made first when a new code is refused for it", async () => {
    const state = servePurgeApi();
    server.use(
      http.post("/company/purge", ({ response }) => {
        state.company = { ...state.company, purge: aScheduledPurge() };
        return response(422).json(
          errorBody("purge_already_scheduled", "Já existe um pedido para apagar esta companhia."),
        );
      }),
    );
    renderActive("?pedido=p0&canal=whatsapp");

    await userEvent.click(await screen.findByRole("button", { name: "Pedir novo código" }));

    expect(await screen.findByText("Já existe um pedido para apagar esta companhia.")).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 2, name: "Pedido registrado" })).toBeInTheDocument();
    expect(screen.getByText(`A companhia será apagada em ${SCHEDULED_AT_TEXT}.`)).toBeInTheDocument();
  });

  it("keeps reading when one of the reads after the code fails", async () => {
    const user = setupUser();
    const state = servePurgeApi();
    let reads = 0;
    server.use(
      http.get("/company", ({ response }) => {
        reads += 1;
        if (reads === 2) return response(500).json(errorBody("internal", "Erro interno. Tente novamente."));
        return response(200).json({ data: state.company });
      }),
    );
    renderActive("?pedido=p1&canal=whatsapp");

    await user.type(await findCodeInput(), "012345");
    await screen.findByText("Código confirmado. Estamos registrando o pedido.");
    for (const expected of [2, 3]) {
      await act(async () => {
        await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS);
      });
      await waitFor(() => expect(reads).toBeGreaterThanOrEqual(expected));
    }

    expect(await screen.findByRole("heading", { level: 2, name: "Pedido registrado" })).toBeInTheDocument();
    expect(reads).toBe(3);
  });

  it("keeps the channel of the URL on the code step after a reload, by e-mail", async () => {
    servePurgeApi();
    renderActive("?pedido=p7&canal=email");

    expect(await screen.findByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
    expect(
      screen.getByText(
        "Enviamos um código de 6 dígitos para l•••@fazenda.com.br. O código vale por 10 minutos. Depois de confirmado, você e os outros donos têm 24 horas para cancelar.",
      ),
    ).toBeInTheDocument();
  });

  it("falls back to the e-mail when the URL asks for WhatsApp and the account has no celular", async () => {
    servePurgeApi({ me: aUser({ phone: "" }) });
    renderActive("?pedido=p7&canal=whatsapp");

    expect(await screen.findByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
    expect(screen.getByText(/Enviamos um código de 6 dígitos para l•••@fazenda\.com\.br\./)).toBeInTheDocument();
  });

  it("falls back to WhatsApp when the URL has no channel or one that does not exist", async () => {
    servePurgeApi();
    renderActive("?pedido=p7&canal=sms");

    expect(await screen.findByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
    expect(
      screen.getByText(/Enviamos um código de 6 dígitos por WhatsApp para \(14\) •••••-1111\./),
    ).toBeInTheDocument();
  });
});

describe("ActiveCompanyPurgePage, asking the code failing", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  it("keeps the choice when the server fails and says it in a toast", async () => {
    const toast = vi.spyOn(notify, "error").mockImplementation(() => 1);
    servePurgeApi();
    server.use(
      http.post("/company/purge", ({ response }) =>
        response(500).json(errorBody("internal", "Erro interno. Tente novamente.")),
      ),
    );
    renderActive();

    await userEvent.click(await screen.findByRole("radio", { name: "E-mail" }));
    await userEvent.click(screen.getByRole("button", { name: "Receber código" }));

    await waitFor(() => expect(toast).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("radio", { name: "E-mail" })).toBeChecked();
    expect(screen.getByRole("button", { name: "Receber código" })).toBeEnabled();
    toast.mockRestore();
  });

  it("disables the choice and says it is asking while the code is requested", async () => {
    servePurgeApi();
    const { gate, release } = deferred();
    server.use(
      http.post("/company/purge", async ({ response }) => {
        await gate;
        return response(202).json({
          data: {
            id: "p1",
            company_id: "c1",
            requested_by: "u1",
            channel: "whatsapp",
            status: "awaiting_code",
            purge_at: null,
            canceled_by: null,
            created_at: "2026-10-16T17:30:00Z",
          },
        });
      }),
    );
    renderActive();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("button", { name: "Pedindo código…" })).toBeDisabled();
    expect(screen.getByRole("radio", { name: "WhatsApp" })).toBeDisabled();
    expect(screen.getByRole("radio", { name: "E-mail" })).toBeDisabled();
    release();
    expect(await screen.findByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
  });

  it("sends the e-mail choice made by keyboard alone", async () => {
    const state = servePurgeApi();
    renderActive();

    await waitFor(() => expect(screen.getByRole("radio", { name: "WhatsApp" })).toHaveFocus());
    await userEvent.keyboard("{ArrowDown>}");
    await waitFor(() => expect(screen.getByRole("radio", { name: "E-mail" })).toBeChecked());
    await userEvent.keyboard("{/ArrowDown}");
    await userEvent.tab();
    expect(screen.getByRole("link", { name: "Cancelar" })).toHaveFocus();
    await userEvent.tab();
    expect(screen.getByRole("button", { name: "Receber código" })).toHaveFocus();
    await userEvent.keyboard("{Enter}");

    expect(await screen.findByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
    expect(state.requests).toEqual([{ target: { kind: "active" }, body: { channel: "email" } }]);
  });
});

describe("RemovedCompanyPurgePage, the whole request", { timeout: 30_000 }, () => {
  beforeEach(() => resetNavigation());

  afterEach(() => {
    vi.useRealTimers();
  });

  it("asks, confirms with the code, and shows the request read from the removed list", async () => {
    const user = setupUser();
    const success = vi.spyOn(notify, "success").mockImplementation(() => 1);
    const state = servePurgeApi({ removed: [aRemovedCompany()] });
    renderRemoved();

    await user.click(await screen.findByRole("button", { name: "Receber código" }));
    await user.type(await findCodeInput(), "012345");

    expect(await screen.findByText("Código confirmado. Estamos registrando o pedido.")).toBeInTheDocument();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(POLL_INTERVAL_MS);
    });

    const heading = await screen.findByRole("heading", { level: 2, name: "Pedido registrado" });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.getByText(`A companhia será apagada em ${SCHEDULED_AT_TEXT}.`)).toBeInTheDocument();
    expect(screen.getByText("Pedido por Lauro Tavares.")).toBeInTheDocument();
    expect(success).toHaveBeenCalledWith(`Pedido registrado. A companhia será apagada em ${SCHEDULED_AT_TEXT}.`);
    expect(state.requests).toEqual([{ target: { kind: "removed", id: "c9" }, body: { channel: "whatsapp" } }]);
    expect(state.confirmations).toEqual([{ purge_request_id: "p1", code: "012345" }]);
    expect(screen.getByRole("button", { name: "Cancelar o pedido" })).toBeInTheDocument();
    success.mockRestore();
  });

  it("shows the trail back to the removed companies, then the page", async () => {
    servePurgeApi({ removed: [aRemovedCompany()] });
    renderRemoved();

    const trail = await screen.findByRole("navigation", { name: "Trilha de navegação" });
    expect(within(trail).getByRole("link", { name: "Companhias removidas" })).toHaveAttribute(
      "href",
      "/companhias/removidas",
    );
    expect(within(trail).getByText("Apagar os dados")).toHaveAttribute("aria-current", "page");
    expect(await screen.findByText("Fazenda Antiga · CPF 529.982.247-25")).toBeInTheDocument();
  });

  it("stays on the code step after a reload, by e-mail, and goes back to the list with Voltar", async () => {
    servePurgeApi({ removed: [aRemovedCompany()] });
    renderRemoved("c9", "?pedido=p3&canal=email");

    expect(await screen.findByRole("heading", { name: "Confirme o pedido" })).toBeInTheDocument();
    expect(screen.getByText(/Enviamos um código de 6 dígitos para l•••@fazenda\.com\.br\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar" })).toHaveAttribute("href", "/companhias/removidas");
  });

  it("shows the file being prepared when the export began before the request was made", async () => {
    servePurgeApi({ removed: [aRemovedCompany()] });
    const exporting = aRemovedCompany({ purge: aScheduledPurge({ status: "exporting" }) });
    server.use(
      http.post("/companies/{id}/purge", ({ response }) => {
        server.use(
          http.get("/companies", ({ response: list }) =>
            list(200).json({ data: [exporting], meta: { page: 1, per_page: 100, total: 1 } }),
          ),
        );
        return response(422).json(
          errorBody("purge_already_scheduled", "Já existe um pedido para apagar esta companhia."),
        );
      }),
    );
    renderRemoved();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    expect(await screen.findByText("Já existe um pedido para apagar esta companhia.")).toBeInTheDocument();
    expect(await screen.findByText("Preparando o arquivo")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Dados exportados" })).toHaveAttribute(
      "href",
      "/companhias/exportacoes",
    );
    expect(screen.queryByRole("button", { name: "Cancelar o pedido" })).not.toBeInTheDocument();
  });

  it("shows the rate limit of the request in the step's alert", async () => {
    servePurgeApi({ removed: [aRemovedCompany()] });
    server.use(
      http.post("/companies/{id}/purge", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto.")),
      ),
    );
    renderRemoved();

    await userEvent.click(await screen.findByRole("button", { name: "Receber código" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Muitas tentativas. Aguarde um minuto.");
  });

  it("finds a removed company that is on the second page of the list", async () => {
    servePurgeApi();
    const others = Array.from({ length: 100 }, (_, index) =>
      aRemovedCompany({ id: `other${index}`, name: `Companhia ${index}` }),
    );
    server.use(
      http.get("/companies", ({ request, response }) => {
        const page = Number(new URL(request.url).searchParams.get("page") ?? 1);
        return response(200).json({
          data: page === 1 ? others : [aRemovedCompany()],
          meta: { page, per_page: 100, total: 101 },
        });
      }),
    );
    renderRemoved("c9");

    expect(
      await screen.findByRole("heading", { level: 1, name: "Apagar os dados de Fazenda Antiga" }),
    ).toBeInTheDocument();
  });

  it("shows the way back to the removed companies on not found", async () => {
    servePurgeApi({ removed: [] });
    renderRemoved("other");

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para companhias removidas" })).toHaveAttribute(
      "href",
      "/companhias/removidas",
    );
  });
});
