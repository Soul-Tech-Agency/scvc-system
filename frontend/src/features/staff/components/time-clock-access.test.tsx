import { act, configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { components } from "@/lib/api/schema";
import { seriousAxeViolations } from "@/test/axe";
import { aPartnerDetail, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { notify } from "@/lib/notify";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { invitationHref } from "../lib/invitation";
import { PARTNER_ID, anEmployee } from "../test/factories";
import { jsonOf, renderPage, serveEmployee, serveMembers } from "../test/helpers";
import { EmployeePage } from "./employee-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Access = components["schemas"]["TimeClockAccessData"];

const PHONE = "+5514999999999";
const OTHER_PHONE = "+5514988887777";
const INVITER = ["employee:read", "employee:update", "time_punch:update", "member:create"];
const INVITED: Access = { state: "invited", phone: PHONE, invited_at: "2026-10-16T12:00:00Z", ready_from: null };
const REGISTERED: Access = { ...INVITED, state: "registered" };
const NOT_INVITED: Access = { state: "not_invited", phone: null, invited_at: null, ready_from: null };
const REFERENCE = "01960000-0000-7000-8000-00000000ref1";
const CONFLICT = errorBody("conflict", "Este registro mudou.");

function serveAccess(first: Access) {
  const current = { access: first, reads: 0 };
  server.use(
    http.get("/employees/{id}/time-clock", ({ response }) => {
      current.reads += 1;
      return response(200).json({ data: current.access });
    }),
  );
  return current;
}

function servePartner(phone: string | null = PHONE) {
  server.use(
    http.get("/partners/{id}", ({ response }) =>
      response(200).json({ data: aPartnerDetail({ id: PARTNER_ID, name: "José da Silva", phone, types: ["employee"] }) }),
    ),
  );
}

function serveInvitation(current: { access: Access }) {
  const phones: unknown[] = [];
  server.use(
    http.post("/employees/{id}/time-clock/invitation", async ({ request, response }) => {
      const { phone } = await jsonOf(request);
      phones.push(phone);
      current.access = { ...INVITED, phone: String(phone) };
      return response(200).json({ data: current.access });
    }),
  );
  return phones;
}

function serveName() {
  const names = { asked: 0 };
  server.use(
    http.post("/employees/{id}/time-clock/account-name", ({ response }) => {
      names.asked += 1;
      return response(200).json({ data: { name: "José S. P.", phone: PHONE, reference: REFERENCE } });
    }),
  );
  return names;
}

function aTab() {
  return { opener: window as unknown, close: vi.fn(), location: { replace: vi.fn() } };
}

function openTabs(tab: ReturnType<typeof aTab> | null) {
  return vi.spyOn(window, "open").mockReturnValue(tab as unknown as Window | null);
}

describe("the time clock invitation on the employee's page", () => {
  beforeEach(() => {
    resetNavigation();
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
    serveMembers([]);
    servePartner();
  });
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it("invites with the phone of the register and opens WhatsApp with the message", async () => {
    serveEmployee(anEmployee());
    const phones = serveInvitation(serveAccess(NOT_INVITED));
    const tab = aTab();
    openTabs(tab);
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);

    await user.click(await screen.findByRole("button", { name: "Convidar para bater o ponto" }));
    const dialog = await screen.findByRole("dialog", { name: "Convidar José da Silva para bater o ponto" });
    await waitFor(() => expect(within(dialog).getByLabelText("Celular do funcionário")).toHaveValue("(14) 99999-9999"));
    expect(within(dialog).getByText("Abrimos o seu WhatsApp com a mensagem pronta. É você quem envia.")).toBeInTheDocument();
    expect(within(dialog).queryByText(/diferente do que está no cadastro/)).toBeNull();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Abrir o WhatsApp" }));

    await waitFor(() => expect(tab.location.replace).toHaveBeenCalledTimes(1));
    expect(phones).toEqual([PHONE]);
    expect(tab.opener).toBeNull();
    expect(String(tab.location.replace.mock.calls[0]?.[0])).toMatch(/^https:\/\/wa\.me\/5514999999999\?text=Ol%C3%A1%2C%20Jos%C3%A9!/);
    expect(await screen.findByText("Convidado em 16/10/2026, no celular (14) 99999-9999. Ainda não criou a conta.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Convidar de novo" })).toBeInTheDocument();
  });

  it("reads the state again after inviting, so a person with an account shows as signed up", async () => {
    serveEmployee(anEmployee());
    const current = serveAccess(NOT_INVITED);
    server.use(
      http.post("/employees/{id}/time-clock/invitation", ({ response }) => {
        current.access = REGISTERED;
        return response(200).json({ data: INVITED });
      }),
    );
    openTabs(aTab());
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Convidar para bater o ponto" }));
    await waitFor(() => expect(screen.getByLabelText("Celular do funcionário")).toHaveValue("(14) 99999-9999"));
    await user.click(screen.getByRole("button", { name: "Abrir o WhatsApp" }));
    expect(await screen.findByText("Cadastrado. Falta você liberar o ponto.")).toBeInTheDocument();
  });

  it("warns when the phone differs from the register, and still invites", async () => {
    serveEmployee(anEmployee());
    const phones = serveInvitation(serveAccess(NOT_INVITED));
    openTabs(aTab());
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Convidar para bater o ponto" }));
    const field = await screen.findByLabelText("Celular do funcionário");
    await waitFor(() => expect(field).toHaveValue("(14) 99999-9999"));
    await user.clear(field);
    await user.type(field, "14988887777");
    expect(
      await screen.findByText("Este celular é diferente do que está no cadastro de José da Silva. Confira antes de enviar. O cadastro não muda."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Abrir o WhatsApp" }));
    await waitFor(() => expect(phones).toEqual([OTHER_PHONE]));
  });

  it("comes with the phone of the register when the last invitation went to another, and says where it went", async () => {
    serveEmployee(anEmployee());
    const phones = serveInvitation(serveAccess({ ...INVITED, phone: OTHER_PHONE }));
    openTabs(aTab());
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Convidar de novo" }));
    const field = await screen.findByLabelText("Celular do funcionário");

    await waitFor(() => expect(field).toHaveValue("(14) 99999-9999"));
    expect(field).toHaveAccessibleDescription(
      /^O campo mostra o celular do cadastro\. O último convite foi para o celular \(14\)\s98888-7777\.$/,
    );
    await user.clear(field);
    await user.type(field, "14977776666");
    expect(field).toHaveAccessibleDescription(/^O último convite foi para o celular \(14\)\s98888-7777\.$/);
    await user.clear(field);
    await user.type(field, "14999999999");
    await user.click(screen.getByRole("button", { name: "Abrir o WhatsApp" }));
    await waitFor(() => expect(phones).toEqual([PHONE]));
  });

  it.each([
    ["the register", "+551488887777", "(14) 8888-7777", "14988887777"],
    ["what was typed", OTHER_PHONE, "(14) 98888-7777", "1488887777"],
  ])("takes a mobile as the same number when only %s lacks the ninth digit", async (_which, registered, shown, typed) => {
    serveEmployee(anEmployee());
    servePartner(registered);
    serveAccess({ ...INVITED, phone: OTHER_PHONE });
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Convidar de novo" }));
    const field = await screen.findByLabelText("Celular do funcionário");
    await waitFor(() => expect(field).toHaveValue(shown));
    expect(field).not.toHaveAccessibleDescription();

    await user.clear(field);
    await user.type(field, "14977776666");
    expect(await screen.findByText(/^Este celular é diferente/)).toBeInTheDocument();
    await user.clear(field);
    await user.type(field, typed);
    expect(screen.queryByText(/^Este celular é diferente/)).toBeNull();
  });

  it("opens WhatsApp with the number the server kept, when it was typed without the ninth digit", async () => {
    serveEmployee(anEmployee());
    servePartner(OTHER_PHONE);
    serveAccess(NOT_INVITED);
    server.use(
      http.post("/employees/{id}/time-clock/invitation", ({ response }) =>
        response(200).json({ data: { ...INVITED, phone: OTHER_PHONE } }),
      ),
    );
    const tab = aTab();
    openTabs(tab);
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Convidar para bater o ponto" }));
    const field = await screen.findByLabelText("Celular do funcionário");
    await waitFor(() => expect(field).toHaveValue("(14) 98888-7777"));
    await user.clear(field);
    await user.type(field, "1488887777");
    await user.click(screen.getByRole("button", { name: "Abrir o WhatsApp" }));

    await waitFor(() => expect(tab.location.replace).toHaveBeenCalledTimes(1));
    expect(String(tab.location.replace.mock.calls[0]?.[0])).toMatch(/^https:\/\/wa\.me\/5514988887777\?/);
  });

  it.each([
    ["has none", null, undefined],
    ["can't be read", PHONE, restrictedTo(...INVITER)],
  ])("comes with the phone of the last invitation when the register %s", async (_why, registered, membership) => {
    serveEmployee(anEmployee());
    servePartner(registered);
    serveAccess({ ...INVITED, phone: OTHER_PHONE });
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />, membership ? { membership } : undefined);
    await user.click(await screen.findByRole("button", { name: "Convidar de novo" }));
    const field = await screen.findByLabelText("Celular do funcionário");

    await waitFor(() => expect(field).toHaveValue("(14) 98888-7777"));
    expect(field).not.toHaveAccessibleDescription();
  });

  it("opens no tab for an invalid phone, and closes it when the invitation is refused", async () => {
    serveEmployee(anEmployee());
    serveAccess(NOT_INVITED);
    servePartner(null);
    server.use(
      http.post("/employees/{id}/time-clock/invitation", ({ response }) =>
        response(429).json(errorBody("too_many_requests", "Muitas tentativas. Tente novamente mais tarde.")),
      ),
    );
    const tab = aTab();
    const open = openTabs(tab);
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Convidar para bater o ponto" }));
    await user.click(await screen.findByRole("button", { name: "Abrir o WhatsApp" }));
    expect(await screen.findByText("Informe o celular com DDD.")).toBeInTheDocument();
    expect(open).not.toHaveBeenCalled();

    await user.type(screen.getByLabelText("Celular do funcionário"), "14999999999");
    await user.click(screen.getByRole("button", { name: "Abrir o WhatsApp" }));
    expect(await screen.findByText("Muitas tentativas. Tente novamente mais tarde.")).toBeInTheDocument();
    expect(tab.close).toHaveBeenCalledTimes(1);
    expect(tab.location.replace).not.toHaveBeenCalled();
  });

  it("gives the focus back to the button when reading the name or saving the invitation fails", async () => {
    serveEmployee(anEmployee());
    serveAccess(REGISTERED);
    const refused = errorBody("too_many_requests", "Muitas tentativas. Tente novamente mais tarde.");
    let answer = Promise.withResolvers<void>();
    server.use(
      http.post("/employees/{id}/time-clock/account-name", async ({ response }) => {
        await answer.promise;
        return response(429).json(refused);
      }),
      http.post("/employees/{id}/time-clock/invitation", async ({ response }) => {
        await answer.promise;
        return response(429).json(refused);
      }),
    );
    openTabs(aTab());
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    const failWithTheFocusOn = async (elsewhere: HTMLElement, button: HTMLElement) => {
      answer = Promise.withResolvers<void>();
      await user.click(button);
      await waitFor(() => expect(button).toBeDisabled());
      act(() => elsewhere.focus());
      answer.resolve();
      await waitFor(() => expect(button).toHaveFocus());
    };

    const release = await screen.findByRole("button", { name: "Liberar o ponto" });
    await failWithTheFocusOn(screen.getByRole("heading", { name: "Acesso ao sistema" }), release);

    await user.click(screen.getByRole("button", { name: "Convidar de novo" }));
    const dialog = await screen.findByRole("dialog");
    await failWithTheFocusOn(dialog, within(dialog).getByRole("button", { name: "Abrir o WhatsApp" }));
  });

  it("announces the new state with the window still open, and reads it with the button", async () => {
    serveEmployee(anEmployee());
    serveInvitation(serveAccess(NOT_INVITED));
    openTabs(null);
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    const section = await screen.findByRole("region", { name: "Acesso ao sistema" });
    const invite = await within(section).findByRole("button", { name: "Convidar para bater o ponto" });
    const state = within(section).getByRole("status");
    expect(state).toBeEmptyDOMElement();
    await user.click(invite);
    await waitFor(() => expect(screen.getByLabelText("Celular do funcionário")).toHaveValue("(14) 99999-9999"));
    await user.click(screen.getByRole("button", { name: "Abrir o WhatsApp" }));

    await waitFor(() => expect(state).toHaveTextContent(/^Convidado em 16\/10\/2026/));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(state.closest("[aria-hidden='true']")).toBeNull();
    expect(invite).toHaveAccessibleDescription(/^Convidado em 16\/10\/2026/);
  });

  it("offers a link when the browser blocks the new tab", async () => {
    serveEmployee(anEmployee());
    const phones = serveInvitation(serveAccess(NOT_INVITED));
    openTabs(null);
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Convidar para bater o ponto" }));
    await waitFor(() => expect(screen.getByLabelText("Celular do funcionário")).toHaveValue("(14) 99999-9999"));
    await user.click(screen.getByRole("button", { name: "Abrir o WhatsApp" }));
    const link = await screen.findByRole("link", { name: "Abrir o WhatsApp" });
    expect(link).toHaveAttribute("href", expect.stringContaining("https://wa.me/5514999999999?text="));
    expect(link).toHaveAttribute("rel", "noopener noreferrer");
    expect(screen.queryByRole("button", { name: "Cancelar" })).toBeNull();
    expect(screen.getByText("O navegador bloqueou o WhatsApp. Toque no botão para abrir.")).toBeInTheDocument();
    await waitFor(() => expect(link).toHaveFocus());
    const field = screen.getByLabelText("Celular do funcionário");
    expect(field).toHaveValue("(14) 99999-9999");
    expect(field).toBeEnabled();
    expect(field).toHaveAttribute("readonly");
    await user.type(field, "1{Enter}");
    expect(field).toHaveValue("(14) 99999-9999");
    expect(phones).toEqual([PHONE]);
    await user.click(within(link.parentElement!).getByRole("button", { name: "Fechar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByText(/^Convidado em 16\/10\/2026/)).toBeInTheDocument();
  });

  it("stays open while the invitation is being saved, and gives up after 15 seconds closing the tab", async () => {
    vi.useRealTimers();
    vi.useFakeTimers({ shouldAdvanceTime: true });
    serveEmployee(anEmployee());
    const current = serveAccess(NOT_INVITED);
    server.use(
      http.post("/employees/{id}/time-clock/invitation", () => {
        current.access = INVITED;
        return new Promise<never>(() => undefined);
      }),
    );
    const tab = aTab();
    openTabs(tab);
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Convidar para bater o ponto" }));
    await waitFor(() => expect(screen.getByLabelText("Celular do funcionário")).toHaveValue("(14) 99999-9999"));
    await user.click(screen.getByRole("button", { name: "Abrir o WhatsApp" }));
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Fechar" }));
    await user.click(document.querySelector("[data-slot='dialog-overlay']")!);
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    expect(tab.close).not.toHaveBeenCalled();

    await act(() => vi.advanceTimersByTimeAsync(15_000));
    expect(await screen.findByText("A requisição demorou demais. Tente novamente em instantes.")).toBeInTheDocument();
    expect(tab.close).toHaveBeenCalledTimes(1);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await screen.findByText(/^Convidado em/)).toBeInTheDocument();
  });

  it("reads the state again when the manager comes back to the page", async () => {
    serveEmployee(anEmployee());
    const current = serveAccess(INVITED);
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByText(/^Convidado em 16\/10\/2026/)).toBeInTheDocument();
    current.access = REGISTERED;
    document.dispatchEvent(new Event("visibilitychange", { bubbles: true }));
    expect(await screen.findByText("Cadastrado. Falta você liberar o ponto.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Dar acesso" })).toBeNull();
  });

  it("shows the name only after the tap, releases, and stays ready while the member is being added", async () => {
    let employee = anEmployee();
    let reads = 0;
    serveEmployee(() => {
      if (employee.user_id === null) return employee;
      reads += 1;
      return reads < 2 ? employee : { ...employee, user_is_member: true, user_phone: PHONE };
    });
    serveAccess(REGISTERED);
    const names = serveName();
    const references: unknown[] = [];
    server.use(
      http.post("/employees/{id}/time-clock/release", async ({ request, response }) => {
        references.push((await jsonOf(request)).reference);
        employee = { ...employee, user_id: "u1", user_is_member: false, user_phone: null };
        return response(200).json({ data: { state: "ready", phone: PHONE, invited_at: null, ready_from: null } });
      }),
    );
    const user = userEvent.setup();
    renderPage(<EmployeePage id={employee.id} />);
    const release = await screen.findByRole("button", { name: "Liberar o ponto" });
    expect(names.asked).toBe(0);
    await user.click(release);
    const dialog = await screen.findByRole("alertdialog", { name: "Liberar o ponto para José da Silva?" });
    expect(
      within(dialog).getByText("A conta do celular (14) 99999-9999 está no nome de José S. P. Confira se é a mesma pessoa. Ela vai ver só o que é dela."),
    ).toBeInTheDocument();
    await user.click(within(dialog).getByRole("button", { name: "É esta pessoa, liberar" }));

    expect(await screen.findByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeInTheDocument();
    expect(screen.queryByText(/não é mais membro da companhia/)).toBeNull();
    expect(references).toEqual([REFERENCE]);
    expect(names.asked).toBe(1);
    await waitFor(() => expect(screen.getByRole("heading", { name: "Acesso ao sistema" })).toHaveFocus());
    await waitFor(() => expect(reads).toBeGreaterThanOrEqual(2));
    expect(await screen.findByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeInTheDocument();
  });

  it.each([
    [true, "Este celular é diferente do que está no cadastro de José da Silva. Confira com a pessoa antes de liberar."],
    [null, "O cadastro de José da Silva não tem celular para comparar."],
    [false, null],
  ])("says before releasing how the phone compares with the register, without partner:read too: %s", async (differs, text) => {
    serveEmployee(anEmployee());
    serveAccess({ ...REGISTERED, differs_from_register: differs });
    serveName();
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />, { membership: restrictedTo(...INVITER) });
    await user.click(await screen.findByRole("button", { name: "Liberar o ponto" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Liberar o ponto para José da Silva?" });

    const notices = within(dialog).queryAllByText(/cadastro de José da Silva/);
    expect(notices.map((notice) => notice.textContent)).toEqual(text ? [text] : []);
    expect(dialog).toHaveAccessibleDescription(
      `${text ? `${text} ` : ""}A conta do celular (14)\u00a099999-9999 está no nome de José S. P. Confira se é a mesma pessoa. Ela vai ver só o que é dela.`,
    );
    expect(within(dialog).getByRole("button", { name: "É esta pessoa, liberar" })).toBeEnabled();
  });

  it("compares the phone of the invitation there is now, not of the one when the page opened", async () => {
    serveEmployee(anEmployee());
    const current = serveAccess({ ...REGISTERED, differs_from_register: false });
    serveName();
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    const release = await screen.findByRole("button", { name: "Liberar o ponto" });
    current.access = { ...REGISTERED, differs_from_register: true };
    await user.click(release);
    const dialog = await screen.findByRole("alertdialog", { name: "Liberar o ponto para José da Silva?" });
    expect(within(dialog).getByText(/^Este celular é diferente do que está no cadastro/)).toBeInTheDocument();
  });

  it("doesn't ask when it can't read the invitation again", async () => {
    serveEmployee(anEmployee());
    serveAccess(REGISTERED);
    serveName();
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    const release = await screen.findByRole("button", { name: "Liberar o ponto" });
    server.use(http.get("/employees/{id}/time-clock", ({ response }) => response.untyped(Response.error())));
    await user.click(release);
    expect(await screen.findByText("Sem conexão com o servidor. Confira a internet e tente de novo.")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await waitFor(() => expect(release).toHaveFocus());
  });

  it("asks for a new look when something changed before the confirmation", async () => {
    serveEmployee(anEmployee());
    const current = serveAccess(REGISTERED);
    serveName();
    server.use(
      http.post("/employees/{id}/time-clock/release", ({ response }) => {
        current.access = INVITED;
        return response(409).json(CONFLICT);
      }),
    );
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Liberar o ponto" }));
    await user.click(await screen.findByRole("button", { name: "É esta pessoa, liberar" }));
    const dialog = await screen.findByRole("alertdialog");
    expect(await within(dialog).findByText("Este registro mudou.")).toBeInTheDocument();
    expect(within(dialog).queryByRole("button", { name: "É esta pessoa, liberar" })).toBeNull();
    await user.click(within(dialog).getByRole("button", { name: "Fechar" }));
    expect(await screen.findByText(/^Convidado em 16\/10\/2026/)).toBeInTheDocument();
  });

  it("counts a release whose answer was lost as done", async () => {
    let employee = anEmployee();
    serveEmployee(() => employee);
    serveAccess(REGISTERED);
    serveName();
    server.use(
      http.post("/employees/{id}/time-clock/release", ({ response }) => {
        employee = { ...employee, user_id: "u1", user_is_member: true, user_phone: PHONE };
        return response.untyped(Response.error());
      }),
    );
    const user = userEvent.setup();
    renderPage(<EmployeePage id={employee.id} />);
    await user.click(await screen.findByRole("button", { name: "Liberar o ponto" }));
    await user.click(await screen.findByRole("button", { name: "É esta pessoa, liberar" }));
    expect(await screen.findByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.queryByText("Sem conexão com o servidor.")).toBeNull();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Acesso ao sistema" })).toHaveFocus());
  });

  it("doesn't read the second tap after a lost answer as a refusal", async () => {
    let employee = anEmployee();
    let offline = false;
    let releases = 0;
    server.use(
      http.get("/employees/{id}", ({ response }) => {
        if (offline) return response.untyped(Response.error());
        return response(200).json({ data: employee });
      }),
    );
    serveAccess(REGISTERED);
    serveName();
    server.use(
      http.get("/employees/{id}/time-clock", ({ response }) =>
        offline ? response.untyped(Response.error()) : response(200).json({ data: REGISTERED }),
      ),
      http.post("/employees/{id}/time-clock/release", ({ response }) => {
        releases += 1;
        if (releases > 1) {
          offline = false;
          return response(409).json(CONFLICT);
        }
        offline = true;
        employee = { ...employee, user_id: "u1", user_is_member: true, user_phone: PHONE };
        return response.untyped(Response.error());
      }),
    );
    const user = userEvent.setup();
    renderPage(<EmployeePage id={employee.id} />);
    await user.click(await screen.findByRole("button", { name: "Liberar o ponto" }));
    const confirm = await screen.findByRole("button", { name: "É esta pessoa, liberar" });
    await user.click(confirm);
    await waitFor(() => expect(confirm).toBeEnabled());
    expect(releases).toBe(1);
    await user.click(confirm);
    expect(await screen.findByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeInTheDocument();
    expect(releases).toBe(2);
    expect(screen.queryByText("Este registro mudou.")).toBeNull();
  });

  it("reads the employee again when the release has no answer in 15 seconds", async () => {
    vi.useRealTimers();
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let employee = anEmployee();
    serveEmployee(() => employee);
    serveAccess(REGISTERED);
    serveName();
    server.use(
      http.post("/employees/{id}/time-clock/release", () => {
        employee = { ...employee, user_id: "u1", user_is_member: true, user_phone: PHONE };
        return new Promise<never>(() => undefined);
      }),
    );
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    renderPage(<EmployeePage id={employee.id} />);
    await user.click(await screen.findByRole("button", { name: "Liberar o ponto" }));
    const confirm = await screen.findByRole("button", { name: "É esta pessoa, liberar" });
    await waitFor(() => expect(getComputedStyle(confirm).pointerEvents).not.toBe("none"));
    await user.click(confirm);
    await act(() => vi.advanceTimersByTimeAsync(14_000));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    await act(() => vi.advanceTimersByTimeAsync(1_500));
    expect(await screen.findByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeInTheDocument();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it.each([
    ["another account", "+5514988887777", 1],
    ["the confirmed account", PHONE, 0],
    ["the confirmed account, signed up without the ninth digit", "+551499999999", 0],
  ])("after a 409, says so only when the employee was linked to another account: %s", async (_case, phone, toasts) => {
    const error = vi.spyOn(notify, "error");
    let employee = anEmployee();
    let reads = 0;
    serveEmployee(() => {
      if (employee.user_id === null) return employee;
      reads += 1;
      return reads < 3 ? employee : { ...employee, user_is_member: true, user_phone: phone };
    });
    serveAccess(REGISTERED);
    serveName();
    server.use(
      http.post("/employees/{id}/time-clock/release", ({ response }) => {
        employee = { ...employee, user_id: "u1", user_is_member: false, user_phone: null };
        return response(409).json(CONFLICT);
      }),
    );
    const user = userEvent.setup();
    renderPage(<EmployeePage id={employee.id} />);
    await user.click(await screen.findByRole("button", { name: "Liberar o ponto" }));
    await user.click(await screen.findByRole("button", { name: "É esta pessoa, liberar" }));
    expect(await screen.findByText(/^Pronto para bater ponto, com o celular/)).toBeInTheDocument();
    await waitFor(() => expect(error).toHaveBeenCalledTimes(toasts));
    if (toasts) expect(error).toHaveBeenCalledWith("Este registro mudou.");
  });

  it("moves the focus to the section when another manager releases with the invitation open", async () => {
    let employee = anEmployee();
    serveEmployee(() => employee);
    const current = serveAccess(INVITED);
    const user = userEvent.setup();
    renderPage(<EmployeePage id={employee.id} />);
    await user.click(await screen.findByRole("button", { name: "Convidar de novo" }));
    expect(await screen.findByRole("dialog")).toBeInTheDocument();
    employee = anEmployee({ user_id: "u1", user_is_member: true, user_phone: PHONE });
    current.access = { state: "ready", phone: PHONE };
    server.use(
      http.post("/employees/{id}/time-clock/invitation", ({ response }) => response(409).json(CONFLICT)),
    );
    openTabs(aTab());
    await user.click(screen.getByRole("button", { name: "Abrir o WhatsApp" }));
    expect(await screen.findByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Acesso ao sistema" })).toHaveFocus());
  });

  it("closes the confirmation when the employee is gone", async () => {
    let gone = false;
    const missing = errorBody("not_found", "Registro não encontrado.");
    serveAccess(REGISTERED);
    serveName();
    server.use(
      http.get("/employees/{id}", ({ response }) =>
        gone ? response(404).json(missing) : response(200).json({ data: anEmployee() }),
      ),
      http.post("/employees/{id}/time-clock/release", ({ response }) => {
        gone = true;
        return response(404).json(missing);
      }),
    );
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Liberar o ponto" }));
    await user.click(await screen.findByRole("button", { name: "É esta pessoa, liberar" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  });

  it("reads the employee again when another manager released first", async () => {
    let reads = 0;
    serveEmployee(() => {
      reads += 1;
      if (reads === 1) return anEmployee();
      return anEmployee({ user_id: "u1", user_is_member: reads > 2, user_phone: reads > 2 ? PHONE : null });
    });
    serveAccess({ state: "not_a_member" });
    renderPage(<EmployeePage id={anEmployee().id} />);
    await waitFor(() => expect(reads).toBe(2));
    expect(screen.queryByText(/^Sem acesso/)).toBeNull();
    expect(screen.queryByText(/não é mais membro/)).toBeNull();
    expect(await screen.findByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Dar acesso" })).toBeNull();
  });

  it("offers the retry when the employee released by another manager can't be read", async () => {
    let reads = 0;
    server.use(
      http.get("/employees/{id}", ({ response }) => {
        reads += 1;
        if (reads === 2) return response.untyped(Response.error());
        return response(200).json({
          data: reads === 1 ? anEmployee() : anEmployee({ user_id: "u1", user_is_member: true, user_phone: PHONE }),
        });
      }),
    );
    serveAccess({ state: "ready", phone: PHONE });
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    const section = await screen.findByRole("region", { name: "Acesso ao sistema" });
    await user.click(await within(section).findByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByText("Pronto para bater ponto, com o celular (14) 99999-9999.")).toBeInTheDocument();
  });

  it("warns that the account isn't a member only after the 10 reads", async () => {
    vi.useRealTimers();
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let reads = 0;
    serveEmployee(() => {
      reads += 1;
      return reads === 1 ? anEmployee() : anEmployee({ user_id: "u1", user_is_member: false });
    });
    serveAccess({ state: "not_a_member" });
    renderPage(<EmployeePage id={anEmployee().id} />);
    await waitFor(() => expect(reads).toBe(2));
    for (let check = 0; check < 9; check += 1) await act(() => vi.advanceTimersByTimeAsync(2_000));
    expect(screen.queryByText(/não é mais membro da companhia/)).toBeNull();
    await act(() => vi.advanceTimersByTimeAsync(4_000));
    expect(await screen.findByText(/não é mais membro da companhia/)).toBeInTheDocument();
    const last = reads;
    await act(() => vi.advanceTimersByTimeAsync(10_000));
    expect(reads).toBe(last);
    expect(last).toBeLessThanOrEqual(12);
  });

  it("forgets the name when the confirmation closes, and closes it after 10 minutes", async () => {
    vi.useRealTimers();
    vi.useFakeTimers({ shouldAdvanceTime: true });
    serveEmployee(anEmployee());
    serveAccess(REGISTERED);
    const names = serveName();
    const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
    renderPage(<EmployeePage id={anEmployee().id} />);
    await user.click(await screen.findByRole("button", { name: "Liberar o ponto" }));
    const back = await screen.findByRole("button", { name: "Voltar" });
    await waitFor(() => expect(getComputedStyle(back).pointerEvents).not.toBe("none"));
    await user.click(back);
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(screen.getByRole("button", { name: "Liberar o ponto" })).toHaveFocus());
    expect(screen.queryByText(/^O tempo para confirmar acabou/)).toBeNull();

    await user.click(screen.getByRole("button", { name: "Liberar o ponto" }));
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(names.asked).toBe(2);
    await act(() => vi.advanceTimersByTimeAsync(9 * 60_000));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    await act(() => vi.advanceTimersByTimeAsync(60_000));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(screen.queryByText(/José S\. P\./)).toBeNull();
    expect(await screen.findByText("O tempo para confirmar acabou. Toque em «Liberar o ponto» de novo.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Liberar o ponto" }));
    expect(await screen.findByRole("alertdialog")).toBeInTheDocument();
    expect(screen.queryByText(/^O tempo para confirmar acabou/)).toBeNull();
  });

  it("offers the retry and the old way when the state can't be read", async () => {
    serveEmployee(anEmployee());
    let fails = true;
    server.use(
      http.get("/employees/{id}/time-clock", ({ response }) =>
        fails
          ? response(403).json(errorBody("forbidden", "Você não tem permissão."))
          : response(200).json({ data: REGISTERED }),
      ),
    );
    const user = userEvent.setup();
    renderPage(<EmployeePage id={anEmployee().id} />);
    const section = await screen.findByRole("region", { name: "Acesso ao sistema" });
    const retry = await within(section).findByRole("button", { name: "Tentar de novo" });
    expect(screen.getByRole("button", { name: "Dar acesso" })).toBeInTheDocument();
    fails = false;
    await user.click(retry);
    expect(await screen.findByText("Cadastrado. Falta você liberar o ponto.")).toBeInTheDocument();
  });

  it("keeps the phone in one piece", async () => {
    serveEmployee(anEmployee());
    serveAccess(INVITED);
    renderPage(<EmployeePage id={anEmployee().id} />);
    const text = await screen.findByText(/^Convidado em/);
    expect(text.textContent).toContain("(14)\u00a099999-9999");
  });

  it("shows only the phone to who can't add members", async () => {
    serveEmployee(anEmployee({ user_id: "u1", user_phone: PHONE, user_is_member: true }));
    renderPage(<EmployeePage id={anEmployee().id} />, {
      membership: restrictedTo("employee:read", "employee:update", "time_punch:update"),
    });
    expect(await screen.findByText(/^Acesso pelo celular/)).toHaveTextContent("Acesso pelo celular (14) 99999-9999");
    expect(screen.queryByText(/Pronto para bater ponto/)).toBeNull();
  });

  it("says from when an employee admitted later can punch", async () => {
    serveEmployee(anEmployee({ admitted_on: "2026-11-02", user_id: "u1", user_phone: PHONE, user_is_member: true }));
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByText("Pronto a partir de 02/11/2026, com o celular (14) 99999-9999.")).toBeInTheDocument();
  });

  it.each(INVITER)("offers no invitation and reads no state without %s", async (missing) => {
    serveEmployee(anEmployee());
    const current = serveAccess(REGISTERED);
    renderPage(<EmployeePage id={anEmployee().id} />, {
      membership: restrictedTo(...INVITER.filter((permission) => permission !== missing)),
    });
    const text =
      missing === "employee:read" ? "Sem permissão para ver esta página" : "Sem acesso. Este funcionário não usa o sistema.";
    expect(await screen.findByText(text)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Convidar/ })).toBeNull();
    expect(current.reads).toBe(0);
  });

  it.each<[string, Parameters<typeof anEmployee>[0]]>([
    ["a terminated employee", { status: "terminated", terminated_on: "2026-10-01" }],
    ["a person who was erased", { partner_name: null }],
  ])("keeps the old text and reads no state for %s", async (_who, overrides) => {
    serveEmployee(anEmployee(overrides));
    const current = serveAccess(REGISTERED);
    renderPage(<EmployeePage id={anEmployee().id} />);
    expect(await screen.findByText("Sem acesso. Este funcionário não usa o sistema.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /Convidar/ })).toBeNull();
    expect(current.reads).toBe(0);
  });
});

describe("invitationHref", () => {
  it("writes the message of the invitation", () => {
    const href = invitationHref(PHONE, "José da Silva", "Cerealista Boa Safra", "https://app.example/cadastro");
    expect(decodeURIComponent(href)).toBe(
      "https://wa.me/5514999999999?text=Olá, José! Para bater o ponto da Cerealista Boa Safra no celular, abra https://app.example/cadastro, toque em «Criar conta» e use este número. O código chega por WhatsApp. Não passe o código a ninguém, nem a mim. Quando terminar, me avise.",
    );
  });
});
