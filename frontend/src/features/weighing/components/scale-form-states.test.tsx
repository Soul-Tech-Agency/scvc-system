import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { delay, http as rawHttp, HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aMember, errorBody } from "@/test/factories";
import { API_URL, http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ME_ID, SCALE_ID, aScale } from "../test/factories";
import { renderPage, serveMe, serveMembers, serveScales } from "../test/helpers";
import { ScaleCreatePage, ScaleEditPage } from "./scale-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const me = aMember({ id: "m1", user_id: ME_ID, name: "Lauro Tavares", role: "owner", permissions: [] });
const ana = aMember({
  id: "m2",
  user_id: "01960000-0000-7000-8000-000000000002",
  name: "Ana Souza",
  permissions: ["ticket:read"],
});

async function submitNamed(name: string) {
  await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), name);
  await userEvent.click(screen.getByRole("button", { name: "Cadastrar balança" }));
}

describe("ScaleCreatePage states", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveMembers([me, ana]);
    vi.restoreAllMocks();
  });

  it("labels the fields, gives the name a hint and a placeholder, and ties the responsible's help to it", async () => {
    renderPage(<ScaleCreatePage />);

    const name = screen.getByRole("textbox", { name: "Nome" });
    expect(name).toHaveAttribute("placeholder", "Ex.: Balança da matriz");
    expect(name).toHaveAttribute("autocomplete", "off");
    expect(name).toHaveAccessibleDescription("Como a balança aparece nas listas e nos tickets.");
    const responsible = await screen.findByRole("combobox", { name: "Responsável" });
    expect(responsible).toHaveAccessibleDescription(
      "Os avisos de tickets esperando vínculo com o estoque aparecem no sininho do sistema. Para ver, a pessoa precisa poder ver os tickets.",
    );
    expect(screen.getByRole("navigation", { name: /breadcrumb|trilha/i })).toHaveTextContent("Balanças");
    expect(screen.queryByText("Para a automação da balança")).not.toBeInTheDocument();
  });

  it("lets the name be typed while the members still load, with a skeleton in the responsible's place", async () => {
    server.use(
      http.get("/members", async ({ response }) => {
        await delay(400);
        return response(200).json({ data: [me, ana], meta: { page: 1, per_page: 100, total: 2 } });
      }),
    );
    renderPage(<ScaleCreatePage />);

    expect(screen.getByTestId("responsible-skeleton")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Balança do porto");
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Balança do porto");
    expect(await screen.findByRole("combobox", { name: "Responsável" })).toHaveTextContent("Lauro Tavares (Você)");
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Balança do porto");
  });

  it("shows 'Cadastrando…' and keeps the form from being used twice while the request runs", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    let calls = 0;
    server.use(
      http.post("/scales", async ({ response }) => {
        calls += 1;
        await hold;
        return response(201).json({ data: aScale({ id: "new-scale" }) });
      }),
    );
    renderPage(<ScaleCreatePage />);
    await screen.findByRole("combobox", { name: "Responsável" });
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Lauro Tavares"));

    await submitNamed("Balança da matriz");

    expect(await screen.findByRole("button", { name: "Cadastrando…" })).toBeDisabled();
    expect(screen.getByRole("textbox", { name: "Nome" })).toBeDisabled();
    release();
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/balanca/balancas/new-scale"));
    expect(calls).toBe(1);
  });

  it("toasts 'Balança cadastrada.' and goes to the new scale's page", async () => {
    const success = vi.spyOn(notify, "success");
    server.use(http.post("/scales", ({ response }) => response(201).json({ data: aScale({ id: "new-scale" }) })));
    renderPage(<ScaleCreatePage />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Lauro Tavares"));

    await submitNamed("Balança da matriz");

    await waitFor(() => expect(success).toHaveBeenCalledWith("Balança cadastrada."));
    expect(router.push).toHaveBeenCalledWith("/balanca/balancas/new-scale");
  });

  it("puts a 422 invalid on the name under the name", async () => {
    server.use(
      http.post("/scales", ({ response }) =>
        response(422).json(errorBody("invalid", "O nome não pode ter caracteres de controle.", "name")),
      ),
    );
    renderPage(<ScaleCreatePage />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Lauro Tavares"));

    await submitNamed("Balança");

    const name = screen.getByRole("textbox", { name: "Nome" });
    expect(await screen.findByText("O nome não pode ter caracteres de controle.")).toBeInTheDocument();
    expect(name).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(name).toHaveFocus());
  });

  it("puts a refused responsible under the responsible and reads the members again", async () => {
    let memberReads = 0;
    server.use(
      http.get("/members", ({ response }) => {
        memberReads += 1;
        return response(200).json({ data: [me, ana], meta: { page: 1, per_page: 100, total: 2 } });
      }),
      http.post("/scales", ({ response }) =>
        response(422).json(
          errorBody("invalid_responsible", "O responsável precisa ser membro da companhia e poder ver os tickets."),
        ),
      ),
    );
    renderPage(<ScaleCreatePage />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Lauro Tavares"));

    await submitNamed("Balança");

    expect(
      await screen.findByText("O responsável precisa ser membro da companhia e poder ver os tickets."),
    ).toBeInTheDocument();
    expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveAttribute("aria-invalid", "true");
    await waitFor(() => expect(memberReads).toBeGreaterThan(1));
  });

  it("shows a conflict at the top with the API's message and no refresh button", async () => {
    server.use(
      http.post("/scales", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo.")),
      ),
    );
    renderPage(<ScaleCreatePage />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Lauro Tavares"));

    await submitNamed("Balança");

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O registro foi alterado ao mesmo tempo.");
    expect(within(alert).queryByRole("button", { name: "Atualizar" })).not.toBeInTheDocument();
  });

  it("toasts a server failure and keeps what was typed", async () => {
    const error = vi.spyOn(notify, "error");
    server.use(
      http.post("/scales", ({ response }) => response(500).json(errorBody("internal", "Erro interno. Tente novamente."))),
    );
    renderPage(<ScaleCreatePage />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Lauro Tavares"));

    await submitNamed("Balança da matriz");

    await waitFor(() => expect(error).toHaveBeenCalledWith("Erro interno. Tente novamente."));
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Balança da matriz");
    expect(router.push).not.toHaveBeenCalled();
  });

  it("toasts a network failure and keeps what was typed", async () => {
    const error = vi.spyOn(notify, "error");
    server.use(rawHttp.post(`${API_URL}/scales`, () => HttpResponse.error()));
    renderPage(<ScaleCreatePage />);
    await waitFor(() => expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Lauro Tavares"));

    await submitNamed("Balança da matriz");

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Balança da matriz");
  });

  it("goes back to the list on Cancelar when nothing was typed", async () => {
    renderPage(<ScaleCreatePage />);

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(router.push).toHaveBeenCalledWith("/balanca/balancas");
  });

  it("asks before discarding what was typed, and lets the person keep editing", async () => {
    renderPage(<ScaleCreatePage />);
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Balança");

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Descartar as alterações?" });
    expect(router.push).not.toHaveBeenCalled();
    await userEvent.click(within(dialog).getByRole("button", { name: "Continuar editando" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Balança");

    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    await userEvent.click(await screen.findByRole("button", { name: "Descartar" }));
    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/balanca/balancas"));
  });

  it("chooses another responsible in the combobox past seven eligible members and sends it", async () => {
    const many = Array.from({ length: 8 }, (_, index) =>
      aMember({ id: `m${index}`, user_id: `u${index}`, name: `Pessoa ${index}`, permissions: ["ticket:read"] }),
    );
    serveMembers(many);
    const bodies: unknown[] = [];
    server.use(
      http.post("/scales", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(201).json({ data: aScale({ id: "new-scale" }) });
      }),
    );
    renderPage(<ScaleCreatePage />, { membership: restrictedTo("scale:create", "member:read") });

    const responsible = await screen.findByRole("combobox", { name: "Responsável" });
    expect(responsible).toHaveTextContent("Escolha o responsável");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Balança");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar balança" }));
    expect(await screen.findByText("Escolha o responsável.")).toBeInTheDocument();

    await userEvent.click(responsible);
    await userEvent.type(await screen.findByRole("combobox", { name: "Buscar responsável" }), "Pessoa 3");
    await userEvent.click(await screen.findByRole("option", { name: /Pessoa 3/ }));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar balança" }));

    await waitFor(() => expect(bodies).toEqual([{ name: "Balança", responsible_user_id: "u3" }]));
  });

  it("states the role of each option of the responsible's list", async () => {
    serveMembers([me, ana]);
    renderPage(<ScaleCreatePage />);

    await userEvent.click(await screen.findByRole("combobox", { name: "Responsável" }));
    const listbox = await screen.findByRole("listbox");
    expect(within(listbox).getByRole("option", { name: /Lauro Tavares \(Você\)/ })).toHaveTextContent("Dono");
    expect(within(listbox).getByRole("option", { name: /Ana Souza/ })).toHaveTextContent("Restringido");
  });
});

describe("ScaleEditPage states", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveMembers([me, ana]);
    vi.restoreAllMocks();
  });

  it("keeps the title area and a skeleton while the scale loads", async () => {
    server.use(
      http.get("/scales/{id}", async ({ response }) => {
        await delay(300);
        return response(200).json({ data: aScale() });
      }),
    );
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    expect(screen.getByRole("heading", { level: 1, name: "Balança" })).toBeInTheDocument();
    expect(screen.getByText("Carregando…").parentElement).toHaveAttribute("aria-busy", "true");
    expect(await screen.findByRole("heading", { level: 1, name: "Balança da matriz" })).toBeInTheDocument();
  });

  it("sends only the responsible when only the responsible changed, and toasts 'Alterações salvas.'", async () => {
    serveScales([aScale()]);
    const success = vi.spyOn(notify, "success");
    const bodies: unknown[] = [];
    server.use(
      http.patch("/scales/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aScale() });
      }),
    );
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    const responsible = await screen.findByRole("combobox", { name: "Responsável" });
    await waitFor(() => expect(responsible).toHaveTextContent("Ana Souza"));
    await userEvent.click(responsible);
    await userEvent.click(await screen.findByRole("option", { name: /Lauro Tavares/ }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(bodies).toEqual([{ responsible_user_id: ME_ID }]));
    expect(success).toHaveBeenCalledWith("Alterações salvas.");
    expect(router.push).toHaveBeenCalledWith("/balanca/balancas");
  });

  it("puts a repeated name under the name when updating", async () => {
    serveScales([aScale()]);
    server.use(
      http.patch("/scales/{id}", ({ response }) =>
        response(409).json(errorBody("scale_name_in_use", "Já existe uma balança com este nome nesta companhia.")),
      ),
    );
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    const name = await screen.findByRole("textbox", { name: "Nome" });
    await userEvent.type(name, " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Já existe uma balança com este nome nesta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(name).toHaveFocus());
  });

  it("shows 'Salvando…' while the update runs", async () => {
    let release: () => void = () => undefined;
    const hold = new Promise<void>((resolve) => {
      release = resolve;
    });
    serveScales([aScale()]);
    server.use(
      http.patch("/scales/{id}", async ({ response }) => {
        await hold;
        return response(200).json({ data: aScale() });
      }),
    );
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));
    expect(await screen.findByRole("button", { name: "Salvando…" })).toBeDisabled();
    release();
  });

  it("asks before discarding an edit", async () => {
    serveScales([aScale()]);
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Nome" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Cancelar" }));
    expect(await screen.findByRole("alertdialog", { name: "Descartar as alterações?" })).toBeInTheDocument();
  });

  it("shows the current responsible as a fixed value without member:read", async () => {
    serveScales([aScale()]);
    renderPage(<ScaleEditPage id={SCALE_ID} />, { membership: restrictedTo("scale:read", "scale:update") });

    expect(await screen.findByRole("textbox", { name: "Nome" })).toBeInTheDocument();
    expect(screen.queryByRole("combobox", { name: "Responsável" })).not.toBeInTheDocument();
    expect(screen.getByText("Ana Souza")).toBeInTheDocument();
    expect(screen.getByText("Só quem pode ver os membros escolhe outro responsável.")).toBeInTheDocument();
  });

  it("names an ex-member as such without member:read", async () => {
    serveScales([aScale({ responsible_name: null })]);
    renderPage(<ScaleEditPage id={SCALE_ID} />, { membership: restrictedTo("scale:read", "scale:update") });

    await screen.findByRole("textbox", { name: "Nome" });
    expect(screen.getByText("Ex-membro")).toBeInTheDocument();
  });

  it("copies the identifier, says 'Copiado' for three seconds, and announces it politely", async () => {
    serveScales([aScale()]);
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    const copy = await screen.findByRole("button", { name: "Copiar o identificador da balança" });
    expect(copy).toHaveTextContent("Copiar");
    await user.click(copy);

    await waitFor(() => expect(writeText).toHaveBeenCalledWith(SCALE_ID));
    const copied = await screen.findByRole("button", { name: "Copiado o identificador da balança" });
    expect(copied).toHaveTextContent("Copiado");
    expect(screen.getAllByRole("status").some((node) => node.textContent === "Identificador copiado.")).toBe(true);
    await waitFor(() => expect(screen.getByRole("button", { name: "Copiar o identificador da balança" })).toBeInTheDocument(), {
      timeout: 4_500,
    });
  });

  it("labels the identifier and leaves it as selectable text", async () => {
    serveScales([aScale()]);
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    await screen.findByRole("heading", { level: 2, name: "Para a automação da balança" });
    const term = screen.getByText("Identificador da balança");
    expect(term.tagName).toBe("DT");
    expect(screen.getByText(SCALE_ID).tagName).toBe("SPAN");
    expect(
      screen.getByText(
        "A automação envia este identificador com cada ticket. Ela também precisa de uma chave de integração que possa criar tickets.",
      ),
    ).toBeInTheDocument();
  });

  it("hides the link to create an integration key without that permission", async () => {
    serveScales([aScale()]);
    renderPage(<ScaleEditPage id={SCALE_ID} />, { membership: restrictedTo("scale:read", "scale:update") });

    await screen.findByRole("heading", { level: 2, name: "Para a automação da balança" });
    expect(screen.queryByRole("link", { name: "Criar chave de integração" })).not.toBeInTheDocument();
  });

  it("removes the scale after the confirmation, toasts, and goes back to the list", async () => {
    serveScales([aScale()]);
    const success = vi.spyOn(notify, "success");
    server.use(
      http.delete("/scales/{id}", ({ response }) =>
        response(200).json({ data: aScale({ deleted_at: "2026-10-15T10:00:00Z" }) }),
      ),
    );
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    await userEvent.click(await screen.findByRole("button", { name: "Remover balança" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Remover a balança Balança da matriz?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Remover" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Balança removida."));
    expect(router.push).toHaveBeenCalledWith("/balanca/balancas");
  });

  it("hides 'Remover balança' without scale:delete", async () => {
    serveScales([aScale()]);
    renderPage(<ScaleEditPage id={SCALE_ID} />, { membership: restrictedTo("scale:read", "scale:update") });

    await screen.findByRole("textbox", { name: "Nome" });
    expect(screen.queryByRole("button", { name: "Remover balança" })).not.toBeInTheDocument();
  });

  it("shows the remove button next to a read-only view for who may only delete", async () => {
    serveScales([aScale()]);
    renderPage(<ScaleEditPage id={SCALE_ID} />, { membership: restrictedTo("scale:read", "scale:delete") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Remover balança" })).toBeInTheDocument();
    expect(screen.getByText("Nome").tagName).toBe("DT");
    expect(screen.getByText("Ana Souza")).toBeInTheDocument();
  });

  it("goes back to the list from the read-only view", async () => {
    serveScales([aScale()]);
    renderPage(<ScaleEditPage id={SCALE_ID} />, { membership: restrictedTo("scale:read") });

    await userEvent.click(await screen.findByRole("button", { name: "Voltar" }));
    expect(router.push).toHaveBeenCalledWith("/balanca/balancas");
  });

  it("shows an error with a retry when the scale cannot be loaded", async () => {
    let attempt = 0;
    server.use(
      http.get("/scales/{id}", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(500).json(errorBody("internal", "Erro interno. Tente novamente."))
          : response(200).json({ data: aScale() });
      }),
    );
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    expect(await screen.findByText("Erro interno. Tente novamente.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Balança da matriz" })).toBeInTheDocument();
  });

  it("shows the forbidden state when the API answers 403 to the read", async () => {
    server.use(
      http.get("/scales/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    expect(await screen.findByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });

  it("is forbidden without scale:read", () => {
    renderPage(<ScaleEditPage id={SCALE_ID} />, { membership: restrictedTo("ticket:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});
