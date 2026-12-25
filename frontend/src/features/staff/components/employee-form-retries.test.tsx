import { act, configure, screen, waitFor } from "@testing-library/react";
import { QueryClient } from "@tanstack/react-query";
import userEvent from "@testing-library/user-event";
import { NuqsTestingAdapter } from "nuqs/adapters/testing";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { partnerKeys } from "@/lib/records/partners";
import { aCompany, aPartner, aPartnerListItem, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import {
  LOST,
  REUSED,
  expectTrailWithoutLink,
  formAlert,
  hold,
  lose,
  open,
  press,
  serveRegister,
  type,
} from "@/test/register-retries";
import { restrictedTo } from "@/test/render";

import { anEmployee } from "../test/factories";
import { jsonOf } from "../test/helpers";
import { EmployeeCreatePage } from "./employee-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 8_000 });

const SUBMIT = "Cadastrar funcionário";
const saved = aPartner({ id: "new-partner", name: "José da Silva", document: "52998224725", types: ["employee"] });
const page = (
  <NuqsTestingAdapter hasMemory>
    <EmployeeCreatePage />
  </NuqsTestingAdapter>
);
const CLERK = restrictedTo("employee:create", "employee:read", "partner:create");

function serve(found?: ReturnType<typeof aPartner>) {
  const employees: Record<string, unknown>[] = [];
  const companies: string[] = [];
  const seen = (request: Request) =>
    companies.push(`${request.method} ${new URL(request.url).pathname} ${request.headers.get("X-Company-Id")}`);
  const world = serveRegister("/partners", { data: saved });
  server.use(
    http.get("/partners", ({ request, response }) => {
      seen(request);
      return response(200).json(pageOf(found ? [aPartnerListItem(found)] : world.saved.size > 0 ? [aPartnerListItem(saved)] : []));
    }),
    http.patch("/partners/{id}", ({ request, response }) => {
      seen(request);
      return response(200).json({ data: saved });
    }),
    http.post("/employees", async ({ request, response }) => {
      seen(request);
      employees.push(await jsonOf(request));
      return response(201).json({ data: anEmployee({ id: "new-employee" }) });
    }),
  );
  return { world, employees, companies };
}

async function fill(document = "52998224725") {
  await userEvent.type(await screen.findByLabelText("CPF ou CNPJ"), document);
  await type("Nome", "José da Silva");
  await press("Continuar");
  await userEvent.type(await screen.findByLabelText("Função"), "Operador");
}

const finished = () => waitFor(() => expect(router.push).toHaveBeenCalledWith("/funcionarios/new-employee"));
const pendingKeys = () => Object.keys(window.sessionStorage).filter((name) => name.startsWith("chave_envio:"));

beforeEach(() => {
  resetNavigation();
  window.sessionStorage.clear();
  setActiveCompanyId("c1");
});

afterEach(() => vi.restoreAllMocks());

describe("the person of a new employee, sent again", () => {
  it("goes on with the person saved first when the member can't look partners up", async () => {
    const { world, employees } = serve();
    open(page, CLERK);
    await fill();
    await lose(world, SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveFocus());
    expect(employees).toEqual([]);

    await press(SUBMIT);
    await finished();
    expect(world.sent[1]).toEqual(world.sent[0]);
    expect(world.sent[0].company).toBe("c1");
    expect(world.saved.size).toBe(1);
    expect(employees).toMatchObject([{ partner_id: "new-partner" }]);
    expect(pendingKeys()).toEqual([]);
  });

  it("reads the partners again after a lost answer", async () => {
    const { world } = serve();
    const invalidate = vi.spyOn(QueryClient.prototype, "invalidateQueries");
    open(page, CLERK);
    await fill();
    await lose(world, SUBMIT);
    expect(invalidate).toHaveBeenCalledWith({ queryKey: partnerKeys.all });
  });

  it("sends for the company the form shows, and starts clean in another", async () => {
    const { world } = serve();
    const inCompany = (id: string) => (
      <ActiveCompanyProvider value={{ company: aCompany({ id }), membership: CLERK }}>{page}</ActiveCompanyProvider>
    );
    const { rerender } = open(inCompany("c1"), CLERK);
    await fill();
    act(() => setActiveCompanyId("c2"));
    await lose(world, SUBMIT);
    expect(world.sent[0].company).toBe("c1");

    rerender(<NuqsTestingAdapter hasMemory>{inCompany("c2")}</NuqsTestingAdapter>);
    expect(await screen.findByLabelText("CPF ou CNPJ")).toHaveValue("");
  });

  it("registers the person and the employee in the company of the form, and goes to the list", async () => {
    const { world, employees, companies } = serve();
    open(page, restrictedTo("employee:create", "employee:read", "partner:create", "partner:read"));
    await screen.findByLabelText("CPF ou CNPJ");
    act(() => setActiveCompanyId("c2"));
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/funcionarios"));
    expect(router.push).toHaveBeenCalledTimes(1);
    expect(world.sent.map(({ company }) => company)).toEqual(["c1"]);
    expect(employees).toHaveLength(1);
    expect(new Set(companies)).toEqual(new Set(["GET /partners c1", "POST /employees c1"]));
  });

  it.each([
    ["after a success", "c1"],
    ["after a success when another tab changed the company", "c2"],
  ])("takes who can't read the employees to the start page %s", async (_, company) => {
    serve();
    open(page, restrictedTo("employee:create", "partner:create"));
    await fill();
    act(() => setActiveCompanyId(company));
    await press(SUBMIT);
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
    expect(router.push).toHaveBeenCalledTimes(1);
  });

  it("takes who can't read the employees to the start page from Cancelar", async () => {
    serve();
    open(page, restrictedTo("employee:create", "partner:create"));
    await press("Cancelar");
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/"));
    expectTrailWithoutLink("Funcionários");
  });

  it.each([
    ["links to the employees", CLERK],
    ["asks who can't read them to ask someone", restrictedTo("employee:create", "partner:create")],
  ])("says the employee may be the one just sent when the first answer was lost, and %s", async (_, membership) => {
    serve();
    let answered = false;
    server.use(
      http.post("/employees", ({ response }) =>
        response.untyped(
          Response.json(
            answered
              ? errorBody("employee_exists", "Esta pessoa já é funcionário ativo desta companhia.")
              : errorBody("internal", "Algo deu errado."),
            { status: answered ? 409 : 500 },
          ),
        ),
      ),
    );
    const error = vi.spyOn(notify, "error");
    open(page, membership);
    await fill();
    await press(SUBMIT);
    await waitFor(() =>
      expect(error).toHaveBeenCalledWith(
        "O cadastro de José da Silva foi salvo, mas não sabemos se o funcionário também foi. Algo deu errado.",
      ),
    );
    answered = true;
    await press(SUBMIT);
    await waitFor(() =>
      expect(formAlert()).toHaveTextContent(
        /^José da Silva já está em Funcionários\. Não sabemos se foi pelo envio anterior: confira se o cargo, a admissão e o salário são os que você informou\.$/,
      ),
    );
    const canRead = membership === CLERK;
    expect(screen.queryAllByRole("link", { name: "Ver os funcionários" })).toHaveLength(canRead ? 1 : 0);
    expect(screen.queryAllByText("Peça a quem vê Funcionários para conferir.")).toHaveLength(canRead ? 0 : 1);
  });

  it("marks the person found as an employee in the company of the form", async () => {
    const { employees, companies } = serve(aPartner({ ...saved, types: ["customer"] }));
    open(page, restrictedTo("employee:create", "employee:read", "partner:update", "partner:read"));
    await userEvent.type(await screen.findByLabelText("CPF ou CNPJ"), "52998224725");
    await screen.findByText(/^Já existe um cadastro com este CPF/);
    await press("Continuar");
    await userEvent.type(await screen.findByLabelText("Função"), "Operador");
    act(() => setActiveCompanyId("c2"));
    await press(SUBMIT);
    await waitFor(() => expect(employees).toHaveLength(1));
    expect(new Set(companies)).toEqual(
      new Set(["GET /partners c1", "PATCH /partners/new-partner c1", "POST /employees c1"]),
    );
  });

  it("takes the person found by the document, and leaves no pending key", async () => {
    const { world, employees } = serve();
    open(page, restrictedTo("employee:create", "employee:read", "partner:create", "partner:read"));
    await fill();
    await lose(world, SUBMIT);
    await press(SUBMIT);
    await finished();
    expect(world.sent).toHaveLength(1);
    expect(employees).toMatchObject([{ partner_id: "new-partner" }]);
    expect(pendingKeys()).toEqual([]);
  });

  it("asks when the person was changed, and saves another only when asked", async () => {
    const { world } = serve();
    open(page, CLERK);
    await fill();
    await lose(world, SUBMIT);
    await press("Voltar");
    await type("Nome", "José da Silva Neto");
    await press("Continuar");
    await press(SUBMIT);
    await waitFor(() => expect(formAlert()).toHaveTextContent(REUSED));
    expect(world.sent[1].key).toBe(world.sent[0].key);
    expect(screen.queryByRole("link", { name: /^Ver parceiros/ })).not.toBeInTheDocument();

    await press("Registrar outro");
    await finished();
    expect(world.sent[2].key).not.toBe(world.sent[0].key);
  });

  it("links to the partners of who can open them", async () => {
    const { world } = serve();
    server.use(http.get("/partners", ({ response }) => response(200).json(pageOf([]))));
    world.removed = true;
    world.resent = true;
    open(page, restrictedTo("employee:create", "employee:read", "partner:create", "partner:read"));
    await fill();
    await press(SUBMIT);
    expect(await screen.findByRole("link", { name: "Ver parceiros (abre em outra aba)" })).toHaveAttribute(
      "href",
      "/parceiros",
    );
  });

  it("keeps the refusal of a document already in use on its field", async () => {
    serve();
    server.use(
      http.post("/partners", ({ response }) =>
        response.untyped(Response.json(errorBody("partner_document_in_use", "Já existe."), { status: 409 })),
      ),
    );
    open(page, CLERK);
    await fill();
    await press(SUBMIT);
    expect(await screen.findByLabelText("CPF ou CNPJ")).toHaveAccessibleDescription(/Já existe um parceiro com este CPF/);
    expect(pendingKeys()).toEqual([]);
  });

  it("tells a lost answer once in a toast when the form was left", async () => {
    const { world } = serve();
    const error = vi.spyOn(notify, "error");
    const release = hold(world);
    world.answers = false;
    const view = open(page, CLERK);
    await fill();
    await press(SUBMIT);
    await waitFor(() => expect(world.sent).toHaveLength(1));
    view.unmount();
    release();
    await waitFor(() => expect(error).toHaveBeenCalledWith(LOST));
    expect(error).toHaveBeenCalledTimes(1);
  });
});
