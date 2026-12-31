import { QueryClientProvider, focusManager, onlineManager } from "@tanstack/react-query";
import { act, configure, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { TooltipProvider } from "@/components/ui/tooltip";
import { ActiveCompanyProvider, type ActiveCompany } from "@/lib/account/active-company-context";
import { useEndSession } from "@/lib/account/end-session";
import { clearActiveCompanyId, setActiveCompanyId } from "@/lib/active-company";
import { createQueryClient } from "@/lib/query-client";
import { openSessionGate } from "@/lib/session-gate";
import { seriousAxeViolations } from "@/test/axe";
import { errorBody } from "@/test/factories";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { createTestQueryClient } from "@/test/render";

import { aDay, aPair, aSheet, anEmployee } from "../test/factories";
import { activeCompany, renderPage, serveOwnEmployee, serveSheet } from "../test/helpers";
import { EmployeeHome } from "./employee-home";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const openPair = aPair("2026-10-16T16:00:00Z", null, { in_progress: true });
const morning = aPair("2026-10-16T10:58:00Z", "2026-10-16T14:30:00Z");
const NOT_LINKED = "Sua conta não está ligada a um cadastro ativo nesta companhia";

function servePunch(reply: () => Response) {
  let calls = 0;
  server.use(
    rawHttp.post(`${API_URL}/time-punches`, () => {
      calls += 1;
      return reply();
    }),
  );
  return () => calls;
}

function companyOf(request: Request): string | null {
  return request.headers.get("X-Company-Id");
}

const queryClient = createTestQueryClient();

function InCompany({ company }: { company: ActiveCompany["company"] }) {
  return (
    <QueryClientProvider client={queryClient}>
      <TooltipProvider>
        <ActiveCompanyProvider value={{ company, membership: { member_id: "m1", role: "restricted", permissions: [] } }}>
          <EmployeeHome />
        </ActiveCompanyProvider>
      </TooltipProvider>
    </QueryClientProvider>
  );
}

function SignOut() {
  const endSession = useEndSession();
  return <button onClick={() => endSession()}>Sair</button>;
}

describe("EmployeeHome", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-16T19:00:00Z"));
  });
  afterEach(() => {
    vi.useRealTimers();
    onlineManager.setOnline(true);
    focusManager.setFocused(undefined);
    clearActiveCompanyId();
    vi.restoreAllMocks();
    window.sessionStorage.clear();
  });

  it("shows who he is, today's punches, and what the next punch will be", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning, openPair])] }), "2026-10-16T19:00:00Z");
    renderPage(<EmployeeHome />);

    expect(await screen.findByText("José da Silva")).toBeInTheDocument();
    expect(screen.getByText("Operador de secador")).toBeInTheDocument();
    expect(screen.getByText("Cerealista Boa Safra")).toBeInTheDocument();
    expect(await screen.findByText("sexta-feira, 16/10/2026")).toBeInTheDocument();
    const list = screen.getByRole("list");
    expect(within(list).getByLabelText("Entrada às 07:58")).toBeInTheDocument();
    expect(within(list).getByLabelText("Saída às 11:30")).toBeInTheDocument();
    expect(within(list).getByLabelText("Entrada às 13:00")).toBeInTheDocument();
    expect(screen.getByText("O próximo ponto será uma Saída.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Registrar ponto" })).toHaveAccessibleDescription("O próximo ponto será uma Saída.");
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("punches with the server's time and says what was recorded", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:00Z");
    servePunch(() => HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 }));
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("O próximo ponto será uma Entrada.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(screen.getByText("Entrada", { selector: "[data-slot='alert-description']" })).toBeInTheDocument();
  });

  it("sends the role he picked against the suggestion, and says the manager will check it", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [openPair])] }), "2026-10-16T19:00:00Z");
    const bodies: unknown[] = [];
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, async ({ request }) => {
        bodies.push(await request.json());
        return HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 });
      }),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Trocar para Entrada" }));
    expect(screen.getByText("O próximo ponto será uma Entrada, como você escolheu. Seu gestor vai conferir.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(bodies).toEqual([expect.objectContaining({ role: "entrada" })]);
  });

  it("asks before a second punch within 5 minutes", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T18:57:00Z", null, { in_progress: true })])] }), "2026-10-16T19:00:00Z");
    const calls = servePunch(() => HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "saida" } }, { status: 201 }));
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("O próximo ponto será uma Saída.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 15:57. Registrar outro?" });
    await user.click(within(dialog).getByRole("button", { name: "Voltar" }));
    expect(calls()).toBe(0);
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(calls()).toBe(1));
  });

  it("sends back the last punch of the reading, and null when there is none", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    const sent: unknown[] = [];
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, async ({ request }) => {
        sent.push(await request.json());
        serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:00Z");
        return HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T14:30:00Z", role: "saida" } }, { status: 201 });
      }),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByLabelText("Saída às 11:30");
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    await waitFor(() => expect(sent).toEqual([{ last_punch_id: null }, { last_punch_id: morning.saida?.punch_id }]));
  });

  it.each([
    ["the connection is lost halfway", () => HttpResponse.error()],
    ["the server fails", () => HttpResponse.json(errorBody("internal", "Erro interno. Tente novamente."), { status: 500 })],
  ])("reads the day again when %s, and says it was registered when it is there", async (_, reply) => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [])] }), "2026-10-16T19:00:00Z");
    const calls = servePunch(() => {
      serveSheet(aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T19:00:00Z", null, { in_progress: true })])] }), "2026-10-16T19:00:05Z");
      return reply();
    });
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(calls()).toBe(1);
  });

  it("never takes a punch the manager added as his own", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    servePunch(() => {
      const added = aPair("2026-10-16T19:00:00Z", null, { in_progress: true });
      serveSheet(aSheet({ days: [aDay("2026-10-16", [{ ...added, entrada: { ...added.entrada, adjusted: true } }])] }), "2026-10-16T19:00:05Z");
      return HttpResponse.error();
    });
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar o ponto.Confira a lista antes de tentar de novo.");
  });

  it.each([
    ["brings no new punch", () => serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:05Z")],
    ["fails", () => server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()))],
  ])("stays uncertain when reading the day again %s", async (_, serveAgain) => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    servePunch(() => {
      serveAgain();
      return HttpResponse.error();
    });
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar o ponto.Confira a lista antes de tentar de novo.");
    expect(screen.queryByText("O ponto não foi registrado.")).not.toBeInTheDocument();
  });

  it("never sends a second punch while an unconfirmed one can't be checked because the list never loaded", async () => {
    serveOwnEmployee(anEmployee());
    server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
    const calls = servePunch(() => HttpResponse.error());
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Não foi possível carregar o ponto de hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    expect(await screen.findByText("Não deu para confirmar o ponto.")).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());

    expect(await screen.findByText("Não deu para confirmar o ponto.")).toBeInTheDocument();
    expect(calls()).toBe(1);
  });

  it.each([
    ["the browser keeps it", () => {}],
    [
      "the browser refuses the storage",
      () => {
        vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
          throw new DOMException("full", "QuotaExceededError");
        });
      },
    ],
  ])("remembers an unconfirmed punch after the page is opened again, until a list is read, when %s", async (_, arrange) => {
    arrange();
    serveOwnEmployee(anEmployee());
    server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
    const calls = servePunch(() => HttpResponse.error());
    const first = renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Não foi possível carregar o ponto de hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    expect(await screen.findByText("Não deu para confirmar o ponto.")).toBeInTheDocument();
    first.unmount();

    renderPage(<EmployeeHome />);
    await screen.findByText("Não foi possível carregar o ponto de hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    expect(await screen.findByText("Não deu para confirmar o ponto.")).toBeInTheDocument();
    expect(calls()).toBe(1);

    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:01:00Z");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await waitFor(() => expect(calls()).toBe(2));
  });

  it("asks before a second punch when the list could not be read after the one just confirmed", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    const sent: unknown[] = [];
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, async ({ request }) => {
        sent.push(await request.json());
        server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
        return HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 });
      }),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Ponto registrado às 16:00.");
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
    vi.setSystemTime(new Date("2026-10-16T19:02:00Z"));
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    const dialog = await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 16:00. Registrar outro?" });
    expect(sent).toHaveLength(1);
    await user.click(within(dialog).getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(sent).toEqual([{ last_punch_id: null }, { last_punch_id: "p9" }]));
  });

  it.each([
    ["a refusal", "month_closed", "Este mês está fechado."],
    ["a list that changed", "punches_changed", "Seus pontos mudaram. Confira a lista antes de registrar de novo."],
  ])("still remembers an earlier unconfirmed punch after %s of the next tap", async (_, code, message) => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:00Z");
    const calls = servePunch(() => {
      server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
      return calls() === 1 ? HttpResponse.error() : HttpResponse.json(errorBody(code, message), { status: 409 });
    });
    const first = renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByLabelText("Saída às 11:30");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Não deu para confirmar o ponto.");
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText(message);
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
    expect(calls()).toBe(2);
    first.unmount();

    renderPage(<EmployeeHome />);
    await screen.findByText("Não foi possível carregar o ponto de hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    expect(await screen.findByText("Não deu para confirmar o ponto.")).toBeInTheDocument();
    expect(calls()).toBe(2);
  });

  describe("the key of the punch", () => {
    const saved = (status: number) =>
      HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status });

    function start(replies: (() => Response)[]) {
      serveOwnEmployee(anEmployee());
      serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:00Z");
      const sent: { key: string | null; company: string | null }[] = [];
      server.use(
        rawHttp.post(`${API_URL}/time-punches`, ({ request }) => {
          sent.push({ key: request.headers.get("Idempotency-Key"), company: companyOf(request) });
          return (replies[sent.length - 1] ?? (() => saved(201)))();
        }),
      );
      return sent;
    }

    async function tap() {
      const button = await screen.findByRole("button", { name: "Registrar ponto" });
      await screen.findByLabelText("Saída às 11:30");
      await waitFor(() => expect(button).toBeEnabled());
      await userEvent.click(button);
    }

    it.each([
      ["no answer", () => HttpResponse.error(), false],
      ["no answer and a reload", () => HttpResponse.error(), true],
      ["a 5xx", () => HttpResponse.json(errorBody("internal", "Erro interno."), { status: 500 }), false],
    ])("goes again in the tap that follows %s, and the saved punch shows once", async (_, lost, reload) => {
      const sent = start([lost, () => saved(200)]);
      const first = renderPage(<EmployeeHome />);
      await tap();
      await screen.findByText("Não deu para confirmar o ponto.");
      if (reload) {
        first.unmount();
        renderPage(<EmployeeHome />);
      }
      vi.setSystemTime(new Date("2026-10-16T19:04:00Z"));
      await tap();

      expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
      expect(sent).toHaveLength(2);
      expect(sent[0].key).toBeTruthy();
      expect(sent[1]).toEqual(sent[0]);
      expect(sent[0].company).toBe(activeCompany.id);
    });

    it("is another one 5 minutes after the punch that had no answer", async () => {
      const sent = start([() => HttpResponse.error()]);
      renderPage(<EmployeeHome />);
      await tap();
      await screen.findByText("Não deu para confirmar o ponto.");
      vi.setSystemTime(new Date("2026-10-16T19:05:00Z"));
      await tap();

      await waitFor(() => expect(sent).toHaveLength(2));
      expect(sent[1].key).not.toBe(sent[0].key);
    });

    it("counts the 5 minutes from the first tap, not from its retries", async () => {
      const sent = start([() => HttpResponse.error(), () => HttpResponse.error()]);
      renderPage(<EmployeeHome />);
      for (const minute of ["00", "04", "06"]) {
        vi.setSystemTime(new Date(`2026-10-16T19:${minute}:00Z`));
        await tap();
        await screen.findByText(minute === "06" ? "Ponto registrado às 16:00." : "Não deu para confirmar o ponto.");
      }

      expect(sent).toHaveLength(3);
      expect(sent[1].key).toBe(sent[0].key);
      expect(sent[2].key).not.toBe(sent[0].key);
    });

    it("is another one when the phone's clock was set back", async () => {
      const sent = start([() => HttpResponse.error()]);
      renderPage(<EmployeeHome />);
      await tap();
      await screen.findByText("Não deu para confirmar o ponto.");
      vi.setSystemTime(new Date("2026-10-16T18:00:00Z"));
      await tap();

      await waitFor(() => expect(sent).toHaveLength(2));
      expect(sent[1].key).not.toBe(sent[0].key);
    });

    it("is another one in Registrar outro after a saved punch", async () => {
      const sent = start([
        () => {
          const now = aPair("2026-10-16T19:00:00Z", null, { in_progress: true });
          serveSheet(aSheet({ days: [aDay("2026-10-16", [morning, now])] }), "2026-10-16T19:00:30Z");
          return saved(201);
        },
      ]);
      renderPage(<EmployeeHome />);
      await tap();
      await screen.findByLabelText("Entrada às 16:00");
      await tap();
      await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Registrar outro" }));

      await waitFor(() => expect(sent).toHaveLength(2));
      expect(sent[1].key).not.toBe(sent[0].key);
    });

    it.each(["idempotency_record_removed", "idempotency_key_reused"])(
      "asks to check the list after %s, and the next tap has another",
      async (code) => {
        const sent = start([
          () => HttpResponse.error(),
          () => HttpResponse.json(errorBody(code, "Toque em Registrar outro."), { status: 422 }),
        ]);
        renderPage(<EmployeeHome />);
        await tap();
        await screen.findByText("Não deu para confirmar o ponto.");
        await tap();
        await waitFor(() => expect(sent).toHaveLength(2));
        expect(await screen.findByText("Não deu para confirmar o ponto.")).toBeInTheDocument();
        expect(screen.queryByText(/Toque em Registrar outro/)).not.toBeInTheDocument();
        await tap();

        await screen.findByText("Ponto registrado às 16:00.");
        expect(sent[1].key).toBe(sent[0].key);
        expect(sent[2].key).not.toBe(sent[0].key);
      },
    );

    it("is another one for who signs in after Sair", async () => {
      const sent = start([() => HttpResponse.error()]);
      const first = renderPage(
        <>
          <EmployeeHome />
          <SignOut />
        </>,
      );
      await tap();
      await screen.findByText("Não deu para confirmar o ponto.");
      await userEvent.click(screen.getByRole("button", { name: "Sair" }));
      first.unmount();
      openSessionGate();
      expect(Object.keys(window.sessionStorage).filter((name) => name.startsWith("chave_envio:"))).toEqual([]);

      renderPage(<EmployeeHome />);
      await tap();
      await waitFor(() => expect(sent).toHaveLength(2));
      expect(sent[1].key).not.toBe(sent[0].key);
    });
  });

  it("sends the last punch of a list loaded after the one just confirmed", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    const sent: unknown[] = [];
    const failReadings = () => server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, async ({ request }) => {
        sent.push(await request.json());
        failReadings();
        return HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 });
      }),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Ponto registrado às 16:00.");
    vi.setSystemTime(new Date("2026-10-16T19:20:00Z"));
    const pair = aPair("2026-10-16T19:00:00Z", "2026-10-16T19:10:00Z");
    serveSheet(aSheet({ days: [aDay("2026-10-16", [pair])] }), "2026-10-16T19:20:00Z");
    await user.click(await screen.findByRole("button", { name: "Atualizar" }));
    await screen.findByLabelText("Saída às 16:10");
    failReadings();
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    await waitFor(() => expect(sent).toEqual([{ last_punch_id: null }, { last_punch_id: pair.saida?.punch_id }]));
  });

  it.each([
    ["not confirmed", () => HttpResponse.error()],
    ["confirmed", () => HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 })],
  ])("keeps a punch %s from the next person who signs in on the same tab", async (_, reply) => {
    serveOwnEmployee(anEmployee({ user_id: "01960000-0000-7000-8000-0000000000a1" }));
    server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
    const sent: unknown[] = [];
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, async ({ request }) => {
        sent.push(await request.text());
        return reply();
      }),
    );
    const first = renderPage(
      <>
        <EmployeeHome />
        <SignOut />
      </>,
    );
    const user = userEvent.setup();
    await screen.findByText("Não foi possível carregar o ponto de hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText(/Não deu para confirmar o ponto\.|Ponto registrado às 16:00\./);
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
    await user.click(screen.getByRole("button", { name: "Sair" }));
    first.unmount();
    openSessionGate();

    serveOwnEmployee(anEmployee({ user_id: "01960000-0000-7000-8000-0000000000b2" }));
    renderPage(<EmployeeHome />);
    await screen.findByText("Não foi possível carregar o ponto de hoje.");
    expect(screen.queryByText("Não deu para confirmar o ponto.")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    await waitFor(() => expect(sent).toHaveLength(2));
    expect(sent[1]).toBe(sent[0]);
    expect(sent[1]).not.toContain("p9");
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("keeps a punch in the company of the tap when the company changes before the answer", async () => {
    const other = { ...activeCompany, id: "01960000-0000-7000-8000-0000000000c2", name: "Fazenda Santa Rita" };
    const taken = aPair("2026-10-16T19:00:01Z", null, { in_progress: true });
    let arrived = false;
    const readings: (string | null)[] = [];
    const punches: (string | null)[] = [];
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      rawHttp.get(`${API_URL}/employees/me`, ({ request }) =>
        HttpResponse.json({ data: { ...anEmployee(), job_title: companyOf(request) === other.id ? "Tratorista" : "Operador de secador" } }),
      ),
      rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, ({ request }) => {
        readings.push(companyOf(request));
        const mine = companyOf(request) === other.id ? morning : arrived ? taken : null;
        return HttpResponse.json({
          data: aSheet({ days: mine ? [aDay("2026-10-16", [mine])] : [] }),
          meta: { server_time: "2026-10-16T19:00:05Z", last_punch_id: mine ? (mine.saida ?? mine.entrada).punch_id : null },
        });
      }),
      rawHttp.post(`${API_URL}/time-punches`, async ({ request }) => {
        punches.push(companyOf(request));
        arrived = true;
        await held;
        return HttpResponse.error();
      }),
    );
    setActiveCompanyId(activeCompany.id);
    const { rerender } = render(<InCompany company={activeCompany} />);
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    fireEvent.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await waitFor(() => expect(punches).toHaveLength(1));
    act(() => setActiveCompanyId(other.id));
    rerender(<InCompany company={other} />);
    await screen.findByText("Tratorista");
    await screen.findByLabelText("Saída às 11:30");
    readings.length = 0;
    release();

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Entrada · Cerealista Boa Safra");
    expect(punches).toEqual([activeCompany.id]);
    expect(readings).toEqual([activeCompany.id]);
  });

  it.each([
    ["the manager disregards the latest one", [morning, openPair], [morning]],
    ["one made an hour before on another phone shows up", [morning], [morning, aPair("2026-10-16T18:00:00Z", null, { in_progress: true })]],
  ])("never announces an older punch as the one just made when %s", async (_, before, after) => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", before)] }), "2026-10-16T19:00:00Z");
    servePunch(() => {
      serveSheet(aSheet({ days: [aDay("2026-10-16", after)] }), "2026-10-16T19:00:05Z");
      return HttpResponse.error();
    });
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByLabelText("Saída às 11:30");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Não deu para confirmar o ponto.Confira a lista antes de tentar de novo.");
    expect(screen.queryByText(/^Ponto registrado às/)).not.toBeInTheDocument();
  });

  it("reads the day again before the tap that follows an unconfirmed punch, and asks when it had arrived late", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    const calls = servePunch(() => HttpResponse.error());
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Não deu para confirmar o ponto.");
    serveSheet(aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T19:00:00Z", null, { in_progress: true })])] }), "2026-10-16T19:01:00Z");
    await user.click(await screen.findByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 16:00. Registrar outro?" })).toBeInTheDocument();
    expect(calls()).toBe(1);
  });

  it.each([
    ["in the same page", false],
    ["after the page is opened again", true],
  ])("asks about a punch that arrived late whatever its age, %s, and then sends its id", async (_, reopen) => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:00Z");
    const sent: unknown[] = [];
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, async ({ request }) => {
        sent.push(await request.json());
        return HttpResponse.error();
      }),
    );
    const first = renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByLabelText("Saída às 11:30");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Não deu para confirmar o ponto.");

    vi.setSystemTime(new Date("2026-10-16T19:07:00Z"));
    const late = aPair("2026-10-16T19:00:00Z", null, { in_progress: true });
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning, late])] }), "2026-10-16T19:07:00Z");
    if (reopen) {
      first.unmount();
      renderPage(<EmployeeHome />);
      await screen.findByLabelText("Entrada às 16:00");
    }
    await user.click(await screen.findByRole("button", { name: "Registrar ponto" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 16:00. Registrar outro?" });
    expect(sent).toHaveLength(1);
    await user.click(within(dialog).getByRole("button", { name: "Registrar outro" }));
    await waitFor(() => expect(sent).toEqual([{ last_punch_id: morning.saida?.punch_id }, { last_punch_id: late.entrada.punch_id }]));
  });

  it("doesn't ask after an unconfirmed punch that never arrived", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:00Z");
    const calls = servePunch(() => HttpResponse.error());
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByLabelText("Saída às 11:30");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Não deu para confirmar o ponto.");
    await user.click(await screen.findByRole("button", { name: "Registrar ponto" }));
    await waitFor(() => expect(calls()).toBe(2));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
  });

  it("asks when the unconfirmed punch arrives only during the next tap", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:00Z");
    const late = aPair("2026-10-16T19:00:00Z", null, { in_progress: true });
    let calls = 0;
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, () => {
        calls += 1;
        if (calls === 1) return HttpResponse.error();
        serveSheet(aSheet({ days: [aDay("2026-10-16", [morning, late])] }), "2026-10-16T19:07:00Z");
        return HttpResponse.json(errorBody("punches_changed", "Seus pontos mudaram. Confira a lista antes de registrar de novo."), { status: 409 });
      }),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByLabelText("Saída às 11:30");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Não deu para confirmar o ponto.");
    vi.setSystemTime(new Date("2026-10-16T19:07:00Z"));
    await user.click(await screen.findByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Seus pontos mudaram. Confira a lista antes de registrar de novo.");
    await user.click(await screen.findByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 16:00. Registrar outro?" })).toBeInTheDocument();
    expect(calls).toBe(2);
  });

  it.each([
    ["asks when the list brings a punch of that tap", true],
    ["doesn't ask about the punches of before it", false],
  ])("after a first tap without any list, %s", async (_, arrived) => {
    serveOwnEmployee(anEmployee());
    server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
    const calls = servePunch(() => HttpResponse.error());
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Não foi possível carregar o ponto de hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Não deu para confirmar o ponto.");
    vi.setSystemTime(new Date("2026-10-16T19:07:00Z"));
    const late = aPair("2026-10-16T19:00:00Z", null, { in_progress: true });
    serveSheet(aSheet({ days: [aDay("2026-10-16", arrived ? [morning, late] : [morning])] }), "2026-10-16T19:07:00Z");
    await user.click(await screen.findByRole("button", { name: "Registrar ponto" }));

    if (arrived) {
      expect(await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 16:00. Registrar outro?" })).toBeInTheDocument();
      expect(calls()).toBe(1);
    } else await waitFor(() => expect(calls()).toBe(2));
  });

  describe("after an unconfirmed punch", () => {
    const late = aPair("2026-10-16T19:00:00Z", null, { in_progress: true });
    const question = { name: "Você já registrou o ponto às 16:00. Registrar outro?" };

    function serveDay(pairs: ReturnType<typeof aPair>[], serverTime: string, overrides: Parameters<typeof aDay>[2] = {}) {
      vi.setSystemTime(new Date(serverTime));
      serveSheet(aSheet({ days: [aDay("2026-10-16", pairs, overrides)] }), serverTime);
    }

    async function tap(user: ReturnType<typeof userEvent.setup>) {
      const button = await screen.findByRole("button", { name: "Registrar ponto" });
      await waitFor(() => expect(button).toBeEnabled());
      await user.click(button);
    }

    it("doesn't ask about an old punch when the manager disregarded the last one", async () => {
      serveOwnEmployee(anEmployee());
      const removed = aPair("2026-10-16T16:00:00Z", null, { in_progress: true });
      serveDay([morning, removed], "2026-10-16T19:00:00Z");
      const calls = servePunch(() => HttpResponse.error());
      renderPage(<EmployeeHome />);
      const user = userEvent.setup();
      await screen.findByLabelText("Entrada às 13:00");
      await tap(user);
      await screen.findByText("Não deu para confirmar o ponto.");
      serveDay([morning], "2026-10-16T19:07:00Z");
      await tap(user);
      await waitFor(() => expect(calls()).toBe(2));
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });

    it("asks about a punch the manager added", async () => {
      serveOwnEmployee(anEmployee());
      serveDay([morning], "2026-10-16T19:00:00Z");
      const calls = servePunch(() => HttpResponse.error());
      renderPage(<EmployeeHome />);
      const user = userEvent.setup();
      await screen.findByLabelText("Saída às 11:30");
      await tap(user);
      await screen.findByText("Não deu para confirmar o ponto.");
      serveDay([morning, { ...late, entrada: { ...late.entrada, adjusted: true } }], "2026-10-16T19:07:00Z");
      await tap(user);
      expect(await screen.findByRole("alertdialog", question)).toBeInTheDocument();
      expect(calls()).toBe(1);
    });

    it("asks again when the answer of 'Registrar outro' is lost and that punch arrives later", async () => {
      serveOwnEmployee(anEmployee());
      serveDay([morning], "2026-10-16T19:00:00Z");
      const calls = servePunch(() => HttpResponse.error());
      renderPage(<EmployeeHome />);
      const user = userEvent.setup();
      await screen.findByLabelText("Saída às 11:30");
      await tap(user);
      await screen.findByText("Não deu para confirmar o ponto.");
      serveDay([morning, late], "2026-10-16T19:07:00Z");
      await tap(user);
      await user.click(within(await screen.findByRole("alertdialog", question)).getByRole("button", { name: "Registrar outro" }));
      await waitFor(() => expect(calls()).toBe(2));
      await screen.findByText("Não deu para confirmar o ponto.");
      serveDay([morning, aPair("2026-10-16T19:00:00Z", "2026-10-16T19:07:00Z")], "2026-10-16T19:14:00Z");
      await tap(user);
      expect(
        await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 16:07. Registrar outro?" }),
      ).toBeInTheDocument();
      expect(calls()).toBe(2);
    });

    it("keeps asking after a reload with the question open, and 'Voltar' answers it", async () => {
      serveOwnEmployee(anEmployee());
      serveDay([morning], "2026-10-16T19:00:00Z");
      const calls = servePunch(() => HttpResponse.error());
      const first = renderPage(<EmployeeHome />);
      const user = userEvent.setup();
      await screen.findByLabelText("Saída às 11:30");
      await tap(user);
      await screen.findByText("Não deu para confirmar o ponto.");
      serveDay([morning, late], "2026-10-16T19:07:00Z");
      await tap(user);
      await screen.findByRole("alertdialog", question);
      first.unmount();

      renderPage(<EmployeeHome />);
      await screen.findByLabelText("Entrada às 16:00");
      await tap(user);
      await user.click(within(await screen.findByRole("alertdialog", question)).getByRole("button", { name: "Voltar" }));
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      await tap(user);
      await waitFor(() => expect(calls()).toBe(2));
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    });

    it("still asks about the lost punch after 'Voltar' on the 5-minute question", async () => {
      serveOwnEmployee(anEmployee());
      const recent = aPair("2026-10-16T18:58:00Z", null, { in_progress: true });
      serveDay([morning, recent], "2026-10-16T19:00:00Z");
      const calls = servePunch(() => HttpResponse.error());
      renderPage(<EmployeeHome />);
      const user = userEvent.setup();
      await screen.findByLabelText("Entrada às 15:58");
      const fiveMinutes = { name: "Você já registrou o ponto às 15:58. Registrar outro?" };
      await tap(user);
      await user.click(within(await screen.findByRole("alertdialog", fiveMinutes)).getByRole("button", { name: "Registrar outro" }));
      await screen.findByText("Não deu para confirmar o ponto.");
      serveDay([morning, recent], "2026-10-16T19:01:00Z");
      await tap(user);
      await user.click(within(await screen.findByRole("alertdialog", fiveMinutes)).getByRole("button", { name: "Voltar" }));
      await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
      serveDay([morning, aPair("2026-10-16T18:58:00Z", "2026-10-16T19:00:00Z")], "2026-10-16T19:09:00Z");
      await tap(user);
      expect(await screen.findByRole("alertdialog", question)).toBeInTheDocument();
      expect(calls()).toBe(1);
    });

    describe("when the month turns", () => {
      const opened = aPair("2026-11-01T01:00:00Z", null, { in_progress: true });
      const closed = aPair("2026-11-01T01:00:00Z", "2026-11-01T03:05:00Z");
      const nextEntrada = aPair("2026-11-01T03:05:00Z", null, { in_progress: true });
      const whole = aPair("2026-10-31T11:00:00Z", "2026-10-31T20:00:00Z");

      function serveMonths(october: ReturnType<typeof aPair>[], november: ReturnType<typeof aPair>[], last: string) {
        vi.setSystemTime(new Date("2026-11-01T03:12:00Z"));
        const months: string[] = [];
        server.use(
          rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, ({ params }) => {
            const month = String(params.month);
            months.push(month);
            const days = month === "2026-11" ? [aDay("2026-11-01", november)] : [aDay("2026-10-31", october)];
            return HttpResponse.json({
              data: aSheet({ month, days }),
              meta: { server_time: "2026-11-01T03:12:00Z", last_punch_id: last },
            });
          }),
        );
        return months;
      }

      async function openOnThe31st(pair: ReturnType<typeof aPair>) {
        serveOwnEmployee(anEmployee());
        vi.setSystemTime(new Date("2026-11-01T02:59:00Z"));
        serveSheet(aSheet({ days: [aDay("2026-10-31", [pair])] }), "2026-11-01T02:59:00Z");
        const calls = servePunch(() => HttpResponse.error());
        renderPage(<EmployeeHome />);
        const user = userEvent.setup();
        await screen.findByLabelText(/^Entrada às/);
        await tap(user);
        await screen.findByText("Não deu para confirmar o ponto.");
        return { calls, user };
      }

      it.each([
        ["the Saída of a pair opened on the 31st", opened, [closed], [], closed.saida!.punch_id],
        ["an Entrada of the new month", whole, [whole], [nextEntrada], nextEntrada.entrada.punch_id],
      ])("reads the new month before deciding, and asks about %s", async (_, before, october, november, last) => {
        const { calls, user } = await openOnThe31st(before);
        const months = serveMonths(october, november, last);
        await tap(user);
        expect(
          await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 00:05. Registrar outro?" }),
        ).toBeInTheDocument();
        expect(months).toContain("2026-11");
        expect(calls()).toBe(1);
      });

      it("sends nothing when the new month can't be read", async () => {
        const { calls, user } = await openOnThe31st(whole);
        serveMonths([whole], [nextEntrada], nextEntrada.entrada.punch_id);
        server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/2026-11`, () => HttpResponse.error()));
        await tap(user);
        await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
        expect(await screen.findByText("Não deu para confirmar o ponto.")).toBeInTheDocument();
        expect(calls()).toBe(1);
        await tap(user);
        await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
        expect(await screen.findByText("Não deu para confirmar o ponto.")).toBeInTheDocument();
        expect(calls()).toBe(1);
      });

      it("sends nothing when he comes back in the new month and it can't be read, and asks once it can", async () => {
        serveOwnEmployee(anEmployee());
        vi.setSystemTime(new Date("2026-11-01T02:59:00Z"));
        serveSheet(aSheet({ days: [aDay("2026-10-31", [whole])] }), "2026-11-01T02:59:00Z");
        const calls = servePunch(() => {
          server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
          return HttpResponse.error();
        });
        const queryClient = createTestQueryClient();
        const first = renderPage(<EmployeeHome />, { queryClient });
        const user = userEvent.setup();
        await screen.findByLabelText(/^Entrada às/);
        await tap(user);
        await screen.findByText("Não deu para confirmar o ponto.");
        expect(calls()).toBe(1);
        first.unmount();

        vi.setSystemTime(new Date("2026-11-01T03:01:00Z"));
        renderPage(<EmployeeHome />, { queryClient });
        await screen.findByText("Não foi possível carregar o ponto de hoje.");
        await tap(user);
        await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
        expect(await screen.findByText("Não deu para confirmar o ponto.")).toBeInTheDocument();
        expect(calls()).toBe(1);

        const lost = aPair("2026-11-01T02:59:00Z", null, { in_progress: true });
        serveMonths([whole, lost], [], lost.entrada.punch_id);
        await tap(user);
        expect(
          await screen.findByRole("alertdialog", { name: "Você já registrou o ponto às 23:59. Registrar outro?" }),
        ).toBeInTheDocument();
        expect(calls()).toBe(1);
      });
    });
  });

  it("offers to load the list again when it could not be read after an unconfirmed punch", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    servePunch(() => {
      server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
      return HttpResponse.error();
    });
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByText("Não deu para confirmar o ponto.");
    serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:05Z");
    await user.click(await screen.findByRole("button", { name: "Atualizar" }));

    expect(await screen.findByLabelText("Saída às 11:30")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();
  });

  it("gives up a punch with no answer after 15 seconds, and the reading after 10 more", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    let aborted = false;
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, ({ request }) => {
        request.signal.addEventListener("abort", () => {
          aborted = true;
        });
        server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => new Promise<Response>(() => {})));
        return new Promise<Response>(() => {});
      }),
    );
    renderPage(<EmployeeHome />);
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout"], shouldAdvanceTime: true, now: new Date("2026-10-16T19:00:00Z") });
    fireEvent.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await act(() => vi.advanceTimersByTimeAsync(14_000));
    expect(aborted).toBe(false);
    expect(screen.getByRole("button", { name: "Registrando…" })).toBeDisabled();
    await act(() => vi.advanceTimersByTimeAsync(2_000));
    expect(aborted).toBe(true);
    await act(() => vi.advanceTimersByTimeAsync(10_000));

    expect(screen.getByRole("alert")).toHaveTextContent("Não deu para confirmar o ponto.");
    expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled();
  });

  it("shows the list again when his punches changed, and never punches by itself", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    const calls = servePunch(() => {
      serveSheet(aSheet({ days: [aDay("2026-10-16", [morning])] }), "2026-10-16T19:00:00Z");
      return HttpResponse.json(errorBody("punches_changed", "Seus pontos mudaram. Confira a lista antes de registrar de novo."), { status: 409 });
    });
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("Seus pontos mudaram. Confira a lista antes de registrar de novo.");
    expect(await screen.findByLabelText("Saída às 11:30")).toBeInTheDocument();
    expect(calls()).toBe(1);
  });

  it("says at once that the punch was not registered in airplane mode, and never sends it later", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    let connected = false;
    const calls = servePunch(() =>
      connected ? HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:20:00Z", role: "entrada" } }, { status: 201 }) : HttpResponse.error(),
    );
    renderPage(<EmployeeHome />, { queryClient: createQueryClient({ onUnauthenticated: vi.fn() }) });
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    act(() => onlineManager.setOnline(false));
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "O ponto não foi registrado.Sem conexão com o servidor. Confira a internet e toque em Registrar ponto de novo. Se continuar, avise seu gestor.",
    );
    server.use(rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, () => HttpResponse.error()));
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await waitFor(() => expect(calls()).toBe(2));
    expect(await screen.findByRole("alert")).toHaveTextContent("O ponto não foi registrado.");

    connected = true;
    await act(async () => {
      onlineManager.setOnline(true);
      await new Promise((resolve) => setTimeout(resolve, 200));
    });
    expect(calls()).toBe(2);
    expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled();
  });

  it("sends one punch for two quick taps after a connection failure", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    let fail = true;
    const calls = servePunch(() =>
      fail ? HttpResponse.error() : HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 }),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByRole("alert");
    fail = false;
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    server.use(
      rawHttp.get(`${API_URL}/employees/me/time-sheets/:month`, async () => {
        await held;
        return HttpResponse.json({ data: aSheet({ days: [] }), meta: { server_time: "2026-10-16T19:00:00Z" } });
      }),
    );
    const button = screen.getByRole("button", { name: "Registrar ponto" });
    await user.click(button);
    await user.click(button);
    expect(button).toBeDisabled();
    release();

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(calls()).toBe(2);
  });

  it("sends one punch for three taps in the same frame and for a tap during the punch", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    let release = () => {};
    const held = new Promise<void>((resolve) => {
      release = resolve;
    });
    let punchPosts = 0;
    server.use(
      rawHttp.post(`${API_URL}/time-punches`, async () => {
        punchPosts += 1;
        await held;
        return HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 });
      }),
    );
    renderPage(<EmployeeHome />);
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    const button = screen.getByRole("button", { name: "Registrar ponto" });
    fireEvent.click(button);
    fireEvent.click(button);
    fireEvent.click(button);
    await waitFor(() => expect(button).toBeDisabled());
    fireEvent.click(button);
    release();

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(punchPosts).toBe(1);
  });

  it("refetches and punches once per tap while offline, then once when back online", async () => {
    serveOwnEmployee(anEmployee());
    const sheet = serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    let online = false;
    const calls = servePunch(() =>
      online ? HttpResponse.json({ data: { id: "p9", punched_at: "2026-10-16T19:00:00Z", role: "entrada" } }, { status: 201 }) : HttpResponse.error(),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await screen.findByRole("alert");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    await waitFor(() => expect(calls()).toBe(2));
    await waitFor(() => expect(screen.getByRole("button", { name: "Registrar ponto" })).toBeEnabled());
    online = true;
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));

    expect(await screen.findByText("Ponto registrado às 16:00.")).toBeInTheDocument();
    expect(calls()).toBe(3);
    expect(sheet.bodies.length).toBeGreaterThanOrEqual(3);
  });

  it("follows the server's day and month, not the phone's clock", async () => {
    serveOwnEmployee(anEmployee());
    const sheet = serveSheet(aSheet({ days: [] }), "2026-11-01T12:00:00Z");
    renderPage(<EmployeeHome />);

    expect(await screen.findByText("domingo, 01/11/2026")).toBeInTheDocument();
    await waitFor(() => expect(sheet.bodies).toContain("2026-11"));
  });

  it("shows the API's refusal when he is not a current employee", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    servePunch(() =>
      HttpResponse.json(errorBody("not_an_employee", "Você não está cadastrado como funcionário ativo desta companhia."), { status: 422 }),
    );
    renderPage(<EmployeeHome />);
    const user = userEvent.setup();
    await screen.findByText("Você ainda não registrou o ponto hoje.");
    await user.click(screen.getByRole("button", { name: "Registrar ponto" }));
    expect(await screen.findByText("Você não está cadastrado como funcionário ativo desta companhia.")).toBeInTheDocument();
  });

  it("tells the start date before the admission, with no punch button", async () => {
    server.use(
      rawHttp.get(`${API_URL}/employees/me`, () =>
        HttpResponse.json(errorBody("not_admitted_yet", "Seu ponto começa em 05/01/2027."), { status: 422 }),
      ),
    );
    renderPage(<EmployeeHome />);
    expect(await screen.findByRole("heading", { name: "Seu ponto começa em 05/01/2027" })).toBeInTheDocument();
    expect(screen.getByText("É a data da sua admissão. Se estiver errada, fale com seu gestor.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Registrar ponto" })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("sends a member with no active record to his manager, and opens by itself when it is linked", async () => {
    vi.useFakeTimers({ toFake: ["Date", "setTimeout", "clearTimeout", "setInterval", "clearInterval"], shouldAdvanceTime: true, now: new Date("2026-10-16T19:00:00Z") });
    serveOwnEmployee(null);
    renderPage(<EmployeeHome />, { membership: { member_id: "m1", role: "restricted", permissions: [] } });
    expect(await screen.findByRole("heading", { name: NOT_LINKED })).toBeInTheDocument();
    expect(screen.getByText("Fale com seu gestor.")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver minhas tarefas" })).toHaveAttribute("href", "/tarefas/minhas");
    expect(screen.getByRole("link", { name: "Minhas tarefas de hoje" })).toHaveAttribute("href", "/tarefas/hoje");

    await act(() => vi.advanceTimersByTimeAsync(16_000));
    expect(screen.getByRole("heading", { name: NOT_LINKED })).toBeInTheDocument();
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    await act(() => vi.advanceTimersByTimeAsync(16_000));
    expect(await screen.findByText("José da Silva")).toBeInTheDocument();
  });

  it.each([
    [NOT_LINKED, () => HttpResponse.json(errorBody("not_found", "Registro não encontrado."), { status: 404 })],
    ["Seu ponto começa em 05/01/2027", () => HttpResponse.json(errorBody("not_admitted_yet", "Seu ponto começa em 05/01/2027."), { status: 422 })],
  ])("keeps the screen and the focus of \"%s\" while it asks again, once per focus", async (title, reply) => {
    let asked = 0;
    let held: Promise<void> | null = null;
    let release = () => {};
    server.use(
      rawHttp.get(`${API_URL}/employees/me`, async () => {
        asked += 1;
        await held;
        return reply();
      }),
    );
    renderPage(<EmployeeHome />, { membership: { member_id: "m1", role: "restricted", permissions: [] } });
    const heading = await screen.findByRole("heading", { name: title });
    const link = screen.queryByRole("link", { name: "Ver minhas tarefas" });
    link?.focus();
    held = new Promise<void>((resolve) => {
      release = resolve;
    });
    act(() => {
      focusManager.setFocused(false);
      focusManager.setFocused(true);
    });
    await waitFor(() => expect(asked).toBe(2));
    expect(heading).toBeInTheDocument();
    expect(screen.queryByText("Carregando…")).not.toBeInTheDocument();
    release();
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));

    expect(heading).toBeInTheDocument();
    if (link) expect(link).toHaveFocus();
    expect(asked).toBe(2);
  });

  it("links to what he has to do today and to his month", async () => {
    serveOwnEmployee(anEmployee());
    serveSheet(aSheet({ days: [] }), "2026-10-16T19:00:00Z");
    renderPage(<EmployeeHome />);
    expect(await screen.findByRole("link", { name: "Minhas tarefas de hoje" })).toHaveAttribute("href", "/tarefas/hoje");
    expect(screen.getByRole("link", { name: "Ver meu ponto do mês" })).toHaveAttribute("href", "/meu-ponto");
  });

  it("explains the page to a member who is not an employee", async () => {
    serveOwnEmployee(null);
    renderPage(<EmployeeHome />);
    expect(await screen.findByText("Você não está cadastrado como funcionário")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver dados da companhia" })).toHaveAttribute("href", "/companhia");
  });

  it("warns about an Entrada open for more than 12 hours", async () => {
    vi.setSystemTime(new Date("2026-10-17T09:30:00Z"));
    serveOwnEmployee(anEmployee());
    serveSheet(
      aSheet({ days: [aDay("2026-10-16", [aPair("2026-10-16T16:00:00Z", null, { in_progress: true })]), aDay("2026-10-17")] }),
      "2026-10-17T09:30:00Z",
    );
    renderPage(<EmployeeHome />);
    expect(await screen.findByText("Em andamento desde ontem, 13:00.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Sua última Entrada, de ontem às 13:00, ainda não tem Saída. Registre o ponto agora; se esqueceu de bater a saída, avise seu gestor: ele corrige.",
      ),
    ).toBeInTheDocument();
  });
});
