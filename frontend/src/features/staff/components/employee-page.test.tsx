import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { seriousAxeViolations } from "@/test/axe";
import { aMember, errorBody, aPartnerDetail } from "@/test/factories";
import { notify } from "@/lib/notify";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { PARTNER_ID, anEmployee } from "../test/factories";
import { jsonOf, renderPage, serveEmployee, serveMembers } from "../test/helpers";
import { whatsAppHref } from "./employee-access-dialog";
import { EmployeePage } from "./employee-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function servePartner() {
  server.use(
    http.get("/partners/{id}", ({ response }) =>
      response(200).json({ data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", phone: "+5514999999999", types: ["employee"] }) }),
    ),
  );
}

describe("EmployeePage", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
    vi.spyOn(notify, "success");
  });
  afterEach(() => vi.useRealTimers());

  it("shows the work, the person, and the access sections", async () => {
    serveEmployee(anEmployee({ notes: "Turno da noite na safra.", user_id: "u1", user_phone: "+5514999999999", user_is_member: true }));
    servePartner();
    serveMembers([aMember({ id: "m1", user_id: "u1", role: "restricted" })]);
    renderPage(<EmployeePage id={anEmployee().id} />);

    expect(await screen.findByRole("heading", { level: 1, name: "José da Silva" })).toBeInTheDocument();
    expect(screen.getByText("Operador de secador · admitido em 01/03/2024")).toBeInTheDocument();
    expect(screen.getByText("Turno da noite na safra.")).toBeInTheDocument();
    expect(screen.getByText("529.982.247-25")).toBeInTheDocument();
    expect(await screen.findByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeInTheDocument();
    expect(await screen.findByRole("link", { name: "Ver as permissões" })).toHaveAttribute("href", "/membros/m1");
    expect(screen.getByRole("button", { name: "Trocar a conta" })).toBeInTheDocument();
    expect(await seriousAxeViolations(document.body)).toEqual([]);
  });

  it("shows a dash and a link to add the celular when the partner has no phone", async () => {
    serveEmployee(anEmployee());
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(200).json({ data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", phone: null, types: ["employee"] }) }),
      ),
    );
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByRole("link", { name: "Adicionar celular" }, { timeout: 20_000 })).toHaveAttribute(
      "href",
      `/parceiros/${PARTNER_ID}/editar`,
    );
  });

  it("hides the add-celular link without partner:update", async () => {
    serveEmployee(anEmployee());
    server.use(
      http.get("/partners/{id}", ({ response }) =>
        response(200).json({ data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", phone: null, types: ["employee"] }) }),
      ),
    );
    renderPage(<EmployeePage id={anEmployee().id} />, { membership: restrictedTo("employee:read", "employee:update", "partner:read") });
    await screen.findByText("Sem telefone", {}, { timeout: 20_000 });
    expect(screen.queryByRole("link", { name: "Adicionar celular" })).toBeNull();
  });

  it("is read-only for a member who may only read", async () => {
    serveEmployee(anEmployee());
    renderPage(<EmployeePage id={anEmployee().id} />, { membership: restrictedTo("employee:read") });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Dar acesso" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Editar" })).not.toBeInTheDocument();
  });

  it.each([
    { kind: "registered" as const, choice: null, text: "Conforme o tipo: aparece mesmo sem marcação" },
    { kind: "contractor" as const, choice: null, text: "Conforme o tipo: aparece só quando bate o ponto" },
    { kind: "registered" as const, choice: false, text: "Aparece só quando bate o ponto" },
  ])("says whether the day's list follows the kind or a choice: $kind, $choice", async ({ kind, choice, text }) => {
    serveEmployee(anEmployee({ kind, expected_to_punch: choice }));
    renderPage(<EmployeePage id={anEmployee().id} />, { membership: restrictedTo("employee:read") });
    expect(await screen.findByText(text)).toBeInTheDocument();
  });

  it("hides giving, switching, and unlinking the account without time_punch:update", async () => {
    serveEmployee(anEmployee());
    const { unmount } = renderPage(<EmployeePage id={anEmployee().id} />, {
      membership: restrictedTo("employee:read", "employee:update", "member:create"),
    });
    expect(await screen.findByText("Sem acesso. Este funcionário não usa o sistema.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Dar acesso" })).not.toBeInTheDocument();
    unmount();

    serveEmployee(anEmployee({ user_id: "u1", user_phone: "+5514999999999", user_is_member: true }));
    renderPage(<EmployeePage id={anEmployee().id} />, {
      membership: restrictedTo("employee:read", "employee:update", "time_punch:update"),
    });
    expect(await screen.findByRole("button", { name: "Desfazer o vínculo" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Trocar a conta" })).not.toBeInTheDocument();
  });

  it("shows the not-found state", async () => {
    serveEmployee(anEmployee({ id: "other" }));
    renderPage(<EmployeePage id="missing" />);
    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
  });

  it("terminates in one step and never removes the member", async () => {
    let employee = anEmployee({ user_id: "u1", user_phone: "+5514999999999", user_is_member: true, user_is_owner: false, user_member_since: "2024-03-01" });
    serveEmployee(() => employee);
    servePartner();
    serveMembers([aMember({ id: "m1", user_id: "u1", role: "restricted" })]);
    const terminations: Record<string, unknown>[] = [];
    let removed = false;
    server.use(
      http.post("/employees/{id}/terminate", async ({ request, response }) => {
        terminations.push(await jsonOf(request));
        employee = { ...employee, terminated_on: "2026-10-31" };
        return response(200).json({ data: employee });
      }),
      http.delete("/members/{id}", ({ response }) => {
        removed = true;
        return response(200).json({ data: { ...aMember({ id: "m1" }), deleted_at: "2026-10-16T15:00:00Z" } });
      }),
    );
    renderPage(<EmployeePage id={employee.id} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Mais ações" }));
    await user.click(screen.getByRole("menuitem", { name: "Desligar" }));

    const dialog = await screen.findByRole("dialog", { name: "Desligar José da Silva" });
    const date = within(dialog).getByLabelText("Último dia de trabalho");
    await user.clear(date);
    await user.type(date, "31102026");
    expect(within(dialog).getByText(/termina em 01\/11\/2026/)).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "Desligar" }));

    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(await screen.findByText(/Último dia de trabalho: 31\/10\/2026/)).toBeInTheDocument();
    expect(terminations).toEqual([{ terminated_on: "2026-10-31" }]);
    expect(notify.success).toHaveBeenCalledExactlyOnceWith("Funcionário desligado.");
    expect(removed).toBe(false);
  });

  describe("a terminated employee", () => {
    const STILL = "Ele foi desligado e ainda tem acesso à companhia.";
    const gone = {
      status: "terminated",
      terminated_on: "2026-09-30",
      user_id: "u1",
      user_phone: "+5514999999999",
      user_is_member: true,
      user_is_owner: false,
      user_member_since: "2024-03-01",
    } as const;

    async function show(overrides: Parameters<typeof anEmployee>[0]) {
      serveEmployee(anEmployee({ ...gone, ...overrides }));
      servePartner();
      serveMembers([aMember({ id: "m1", user_id: "u1", role: "restricted" })]);
      renderPage(<EmployeePage id={anEmployee().id} />);
      await screen.findByRole("heading", { level: 1, name: "José da Silva" });
    }

    async function openUndo() {
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "Mais ações" }));
      expect(screen.queryByRole("menuitem", { name: "Desligar" })).not.toBeInTheDocument();
      await user.click(screen.getByRole("menuitem", { name: "Desfazer o desligamento" }));
      return { user, dialog: await screen.findByRole("alertdialog", { name: "Desfazer o desligamento de José da Silva?" }) };
    }

    it("added back after the last day still has the access, and only Membros removes it", async () => {
      await show({ user_member_since: "2026-10-05" });
      expect(screen.getByText(STILL)).toBeInTheDocument();
      expect(await screen.findByRole("link", { name: "Ver as permissões" })).toHaveAttribute("href", "/membros/m1");
      expect(screen.queryByRole("button", { name: "Remover o acesso" })).not.toBeInTheDocument();
      expect(await seriousAxeViolations(document.body)).toEqual([]);
    });

    it("who is an owner is said to be one", async () => {
      await show({ user_is_owner: true });
      expect(screen.getByText(`${STILL} Ele é dono da companhia.`)).toBeInTheDocument();
    });

    it("who was rehired is said to keep the access", async () => {
      await show({ user_rehired: true });
      expect(screen.getByText("Ele foi admitido de novo e continua com o acesso.")).toBeInTheDocument();
      expect(screen.queryByText(STILL)).not.toBeInTheDocument();
    });

    it("who is still a member is said to have the access, and undoing says nothing about it", async () => {
      await show({});
      expect(screen.getByText(STILL)).toBeInTheDocument();
      const { dialog } = await openUndo();
      expect(dialog).toHaveAccessibleDescription("Ele volta a aparecer como Ativo.");
    });

    it("who lost the access: undoing says it does not come back", async () => {
      const updates: Record<string, unknown>[] = [];
      server.use(
        http.patch("/employees/{id}", async ({ request, response }) => {
          updates.push(await jsonOf(request));
          return response(200).json({ data: anEmployee({ user_id: "u1", user_is_member: false, user_is_owner: false }) });
        }),
      );
      await show({ user_is_member: false, user_member_since: null });
      expect(screen.getByRole("button", { name: "Dar acesso de novo" })).toBeInTheDocument();
      const { user, dialog } = await openUndo();
      expect(dialog).toHaveAccessibleDescription(
        "Ele volta a aparecer como Ativo. Desfazer o desligamento não devolve o acesso. Para José voltar a usar o sistema, adicione-o de novo como membro.",
      );
      expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
      await user.click(within(dialog).getByRole("button", { name: "Desfazer o desligamento" }));
      await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Desligamento desfeito."));
      expect(updates).toEqual([{ terminated_on: null, version: 3 }]);
    });

    it("with no account: undoing says nothing about the access", async () => {
      await show({ user_id: null, user_phone: null, user_is_member: null, user_is_owner: null, user_member_since: null });
      const { dialog } = await openUndo();
      expect(dialog).toHaveAccessibleDescription("Ele volta a aparecer como Ativo.");
    });

    it.each([
      ["the person has another active record", 409, "employee_exists", "Esta pessoa já é funcionário ativo desta companhia."],
      [
        "it would change a closed month",
        422,
        "month_closed",
        "O ponto de 10/2026 já está fechado, e esta alteração mudaria o que ele mostra. Escolha outra data ou peça ao dono para reabrir o mês.",
      ],
    ] as const)("keeps the undo open with the API's message when %s", async (_, status, code, message) => {
      server.use(http.patch("/employees/{id}", ({ response }) => response(status).json(errorBody(code, message))));
      await show({ user_is_member: false, user_member_since: null });
      const { user, dialog } = await openUndo();
      await user.click(within(dialog).getByRole("button", { name: "Desfazer o desligamento" }));
      expect(await within(dialog).findByText(message)).toBeInTheDocument();
      expect(notify.success).not.toHaveBeenCalled();
    });
  });

  describe("right after a termination", () => {
    const STILL = "Ele foi desligado e ainda tem acesso à companhia.";
    const linked = {
      user_id: "u1",
      user_phone: "+5514999999999",
      user_is_member: true,
      user_is_owner: false,
      user_member_since: "2024-03-01",
    };

    async function terminate(lastDay: string, overrides: Parameters<typeof anEmployee>[0] = {}) {
      vi.useFakeTimers({ shouldAdvanceTime: true, now: new Date("2026-10-16T15:00:00Z") });
      const state = { employee: anEmployee({ ...linked, ...overrides }), reads: 0 };
      serveEmployee(() => {
        state.reads += 1;
        return state.employee;
      });
      servePartner();
      serveMembers([]);
      server.use(
        http.post("/employees/{id}/terminate", async ({ request, response }) => {
          const terminated_on = String((await jsonOf(request)).terminated_on);
          state.employee = { ...state.employee, terminated_on, status: terminated_on < "2026-10-16" ? "terminated" : "active" };
          return response(200).json({ data: state.employee });
        }),
      );
      const view = renderPage(<EmployeePage id={anEmployee().id} />);
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.click(await screen.findByRole("button", { name: "Mais ações" }));
      await user.click(screen.getByRole("menuitem", { name: "Desligar" }));
      const dialog = await screen.findByRole("dialog", { name: "Desligar José da Silva" });
      const date = within(dialog).getByLabelText("Último dia de trabalho");
      await user.clear(date);
      await user.type(date, `${lastDay}{Enter}`);
      await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
      return { state, view, after: state.reads };
    }

    const pass = (milliseconds: number) => act(() => vi.advanceTimersByTimeAsync(milliseconds));

    it("with a past date, reads the employee again after five seconds and shows the access ended", async () => {
      const { state, after } = await terminate("15102026");
      expect(await screen.findByText(STILL)).toBeInTheDocument();
      state.employee = { ...state.employee, user_is_member: false, user_member_since: null };
      await pass(3_000);
      expect(state.reads).toBe(after);
      await pass(2_000);
      expect(await screen.findByRole("button", { name: "Dar acesso de novo" })).toBeInTheDocument();
      expect(screen.queryByText(STILL)).not.toBeInTheDocument();
      expect(state.reads).toBe(after + 1);
    });

    it("reads only once when the person is still a member", async () => {
      const { state, after } = await terminate("15102026");
      await pass(5_000);
      await waitFor(() => expect(state.reads).toBe(after + 1));
      await pass(30_000);
      expect(state.reads).toBe(after + 1);
      expect(screen.getByText(STILL)).toBeInTheDocument();
    });

    it.each([
      ["an owner", "15102026", { user_is_owner: true }],
      ["a member added after the last day", "15102026", { user_member_since: "2026-10-16" }],
      ["a former member", "15102026", { user_is_member: false, user_member_since: null }],
      ["who was rehired", "15102026", { user_rehired: true }],
      ["a termination today", "16102026", {}],
      ["a termination to come", "30102026", {}],
    ])("does not read again for %s", async (_, lastDay, overrides) => {
      const { state, after } = await terminate(lastDay, overrides);
      await pass(10_000);
      expect(state.reads).toBe(after);
    });

    it("does not read again once the page is closed", async () => {
      const { state, view, after } = await terminate("15102026");
      view.unmount();
      await pass(10_000);
      expect(state.reads).toBe(after);
    });
  });

  it("does not read again when it opens on an employee terminated before", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true, now: new Date("2026-10-16T15:00:00Z") });
    let reads = 0;
    serveEmployee(() => {
      reads += 1;
      return anEmployee({
        status: "terminated",
        terminated_on: "2026-09-30",
        user_id: "u1",
        user_is_member: true,
        user_is_owner: false,
        user_member_since: "2024-03-01",
      });
    });
    servePartner();
    serveMembers([]);
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByText("Ele foi desligado e ainda tem acesso à companhia.")).toBeInTheDocument();
    await act(() => vi.advanceTimersByTimeAsync(10_000));
    expect(reads).toBe(1);
  });

  it("is read-only for a member who could only remove members", async () => {
    serveEmployee(anEmployee());
    serveMembers([]);
    renderPage(<EmployeePage id={anEmployee().id} />, { membership: restrictedTo("employee:read", "member:read", "member:delete") });
    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
  });

  it("puts the API's date error under the field", async () => {
    serveEmployee(anEmployee());
    servePartner();
    server.use(
      http.post("/employees/{id}/terminate", ({ response }) =>
        response(422).json(
          errorBody("invalid", "O desligamento não pode ser antes da admissão nem da última marcação de ponto.", "terminated_on"),
        ),
      ),
    );
    renderPage(<EmployeePage id={anEmployee().id} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Mais ações" }));
    await user.click(screen.getByRole("menuitem", { name: "Desligar" }));
    const dialog = await screen.findByRole("dialog", { name: "Desligar José da Silva" });
    await user.click(within(dialog).getByRole("button", { name: "Desligar" }));
    expect(
      await within(dialog).findByText("O desligamento não pode ser antes da admissão nem da última marcação de ponto."),
    ).toBeInTheDocument();
  });

  it("leaves for the list after a removal without reading the removed employee again", async () => {
    let removed = false;
    let readsAfterRemoval = 0;
    server.use(
      http.get("/employees/{id}", ({ response }) => {
        if (removed) readsAfterRemoval += 1;
        return removed
          ? response(404).json(errorBody("not_found", "Registro não encontrado."))
          : response(200).json({ data: anEmployee() });
      }),
      http.delete("/employees/{id}", ({ response }) => {
        removed = true;
        return response(200).json({ data: { ...anEmployee(), deleted_at: "2026-10-16T12:00:00Z" } });
      }),
    );
    servePartner();
    renderPage(<EmployeePage id={anEmployee().id} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Mais ações" }));
    await user.click(screen.getByRole("menuitem", { name: "Remover funcionário" }));
    await user.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/funcionarios"));
    expect(readsAfterRemoval).toBe(0);
    expect(screen.getByRole("heading", { level: 1, name: "José da Silva" })).toBeInTheDocument();
  });

  it("gives access: adds the member without permissions and links the account", async () => {
    let employee = anEmployee();
    serveEmployee(() => employee);
    servePartner();
    const members: Record<string, unknown>[] = [];
    const links: Record<string, unknown>[] = [];
    server.use(
      http.post("/members", async ({ request, response }) => {
        members.push(await jsonOf(request));
        return response(201).json({ data: { ...aMember({ id: "m9", user_id: "u9", phone: "+5514999999999" }), deleted_at: null } });
      }),
      http.patch("/employees/{id}", async ({ request, response }) => {
        links.push(await jsonOf(request));
        employee = { ...employee, user_id: "u9", user_phone: "+5514999999999", user_is_member: true };
        return response(200).json({ data: employee });
      }),
    );
    renderPage(<EmployeePage id={employee.id} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Dar acesso" }));
    const dialog = await screen.findByRole("dialog", { name: "Dar acesso a José da Silva" });
    await waitFor(() => expect(within(dialog).getByLabelText("Celular da conta")).toHaveValue("(14) 99999-9999"));
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Dar acesso" }));

    await waitFor(() => expect(links).toEqual([{ user_id: "u9", version: 3 }]));
    expect(members).toEqual([{ contact: "+5514999999999", role: "restricted", permissions: [] }]);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Acesso dado a José da Silva."));
  });

  it("explains how to sign up when there is no account with that phone", async () => {
    serveEmployee(anEmployee());
    servePartner();
    server.use(
      http.post("/members", ({ response }) =>
        response(422).json(
          errorBody("user_not_found", "Nenhuma conta confirmada com este e-mail ou telefone. Peça para a pessoa se cadastrar primeiro."),
        ),
      ),
    );
    renderPage(<EmployeePage id={anEmployee().id} />);
    const user = userEvent.setup();
    await user.click(await screen.findByRole("button", { name: "Dar acesso" }));
    const dialog = await screen.findByRole("dialog", { name: "Dar acesso a José da Silva" });
    await waitFor(() => expect(within(dialog).getByLabelText("Celular da conta")).toHaveValue("(14) 99999-9999"));
    await user.click(within(dialog).getByRole("button", { name: "Dar acesso" }));

    expect(await within(dialog).findByText(/Nenhuma conta confirmada com este e-mail ou telefone/)).toBeInTheDocument();
    expect(within(dialog).getByRole("heading", { name: "Como a pessoa se cadastra" })).toBeInTheDocument();
    expect(within(dialog).getByRole("link", { name: "Enviar pelo WhatsApp" })).toHaveAttribute("rel", "noopener noreferrer");
  });
});

describe("whatsAppHref", () => {
  it("writes the ready message to the employee's phone", () => {
    const href = whatsAppHref("+5514999999999", "José da Silva", "Cerealista Boa Safra", "https://app.example/cadastro");
    expect(href.startsWith("https://wa.me/5514999999999?text=")).toBe(true);
    expect(decodeURIComponent(href.split("text=")[1] ?? "")).toBe(
      "Olá, José! Para usar o ponto da Cerealista Boa Safra no celular, abra https://app.example/cadastro, toque em «Criar conta» e use este celular. O código chega por WhatsApp. Não passe o código a ninguém, nem a mim.",
    );
  });
});
