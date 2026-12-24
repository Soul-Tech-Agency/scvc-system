import { configure, screen, waitFor, within } from "@testing-library/react";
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
    expect(await screen.findByText("Acesso pelo celular")).toBeInTheDocument();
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

  it("terminates, then asks to remove the access and removes the member", async () => {
    let employee = anEmployee({ user_id: "u1", user_phone: "+5514999999999", user_is_member: true });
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
    await user.click(within(dialog).getByRole("button", { name: "Desligar" }));

    const step2 = await screen.findByRole("dialog", { name: "Remover o acesso de José à companhia?" });
    expect(within(step2).getByText(/Ele ainda trabalha até 31\/10\/2026/)).toBeInTheDocument();
    expect(within(step2).getByRole("button", { name: "Manter o acesso" })).toHaveFocus();
    expect(await seriousAxeViolations(document.body, { modalOpen: true })).toEqual([]);
    await user.click(within(step2).getByRole("button", { name: "Remover o acesso" }));

    await waitFor(() => expect(removed).toBe(true));
    expect(terminations).toEqual([{ terminated_on: "2026-10-31" }]);
    await waitFor(() => expect(notify.success).toHaveBeenCalledWith("Funcionário desligado. Acesso removido."));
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
      "Olá, José! Para usar o ponto da Cerealista Boa Safra no celular, abra https://app.example/cadastro, toque em «Criar conta» e use este celular. O código chega por WhatsApp.",
    );
  });
});
