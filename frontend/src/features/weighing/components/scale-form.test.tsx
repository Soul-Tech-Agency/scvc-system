import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { aMember, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation, router } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { ME_ID, SCALE_ID, aScale } from "../test/factories";
import { renderPage, serveMe, serveMembers, serveScales } from "../test/helpers";
import { ScaleCreatePage, ScaleEditPage, markScaleCreated } from "./scale-form";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const me = aMember({ id: "m1", user_id: ME_ID, name: "Lauro Tavares", role: "owner", permissions: [] });
const ana = aMember({ id: "m2", user_id: "01960000-0000-7000-8000-000000000002", name: "Ana Souza", permissions: ["ticket:read"] });
const pedro = aMember({ id: "m3", user_id: "u3", name: "Pedro Lima", permissions: ["partner:read"] });

function captureBody(method: "post" | "patch") {
  const bodies: unknown[] = [];
  if (method === "post") {
    server.use(
      http.post("/scales", async ({ request, response }) => {
        const body = await request.json();
        bodies.push(body);
        return response(201).json({ data: aScale({ id: "new-scale", name: body.name }) });
      }),
    );
  } else {
    server.use(
      http.patch("/scales/{id}", async ({ request, response }) => {
        bodies.push(await request.json());
        return response(200).json({ data: aScale() });
      }),
    );
  }
  return bodies;
}

describe("ScaleCreatePage", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveMembers([me, ana, pedro]);
  });

  it("starts with the viewer as the responsible and offers only who can see tickets", async () => {
    const bodies = captureBody("post");
    renderPage(<ScaleCreatePage />);

    expect(screen.getByRole("heading", { level: 1, name: "Nova balança" })).toBeInTheDocument();
    const name = screen.getByRole("textbox", { name: "Nome" });
    expect(name).toHaveFocus();
    const responsible = await screen.findByRole("combobox", { name: "Responsável" });
    await waitFor(() => expect(responsible).toHaveTextContent("Lauro Tavares (Você)"));

    await userEvent.click(responsible);
    const listbox = await screen.findByRole("listbox");
    expect(within(listbox).getByRole("option", { name: /Ana Souza/ })).toHaveTextContent("Restringido");
    expect(within(listbox).queryByRole("option", { name: /Pedro Lima/ })).not.toBeInTheDocument();
    await userEvent.click(within(listbox).getByRole("option", { name: /Ana Souza/ }));

    await userEvent.type(name, "  Balança da matriz  ");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar balança" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/balanca/balancas/new-scale"));
    expect(bodies).toEqual([{ name: "Balança da matriz", responsible_user_id: ana.user_id }]);
  });

  it("validates the name before sending", async () => {
    renderPage(<ScaleCreatePage />);
    await screen.findByRole("combobox", { name: "Responsável" });

    await userEvent.click(screen.getByRole("button", { name: "Cadastrar balança" }));
    expect(await screen.findByText("Informe o nome da balança.")).toBeInTheDocument();

    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "x".repeat(201));
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar balança" }));
    expect(await screen.findByText("Use no máximo 200 caracteres.")).toBeInTheDocument();
  });

  it("puts a repeated name under the name and a refused responsible under the responsible", async () => {
    let attempt = 0;
    server.use(
      http.post("/scales", ({ response }) => {
        attempt += 1;
        return attempt === 1
          ? response(409).json(
              errorBody("scale_name_in_use", "Já existe uma balança com este nome nesta companhia."),
            )
          : response(422).json(
              errorBody(
                "invalid_responsible",
                "O responsável precisa ser membro da companhia e poder ver os tickets.",
              ),
            );
      }),
    );
    renderPage(<ScaleCreatePage />);
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Responsável" })).toHaveTextContent("Lauro Tavares (Você)"),
    );
    const name = screen.getByRole("textbox", { name: "Nome" });
    await userEvent.type(name, "Balança da matriz");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar balança" }));

    expect(await screen.findByText("Já existe uma balança com este nome nesta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(name).toHaveFocus());

    await userEvent.type(name, " 2");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar balança" }));
    expect(
      await screen.findByText("O responsável precisa ser membro da companhia e poder ver os tickets."),
    ).toBeInTheDocument();
  });

  it("without member:read, shows the viewer as the responsible", async () => {
    const bodies = captureBody("post");
    renderPage(<ScaleCreatePage />, { membership: restrictedTo("scale:create", "ticket:read") });

    expect(await screen.findByText("Lauro Tavares")).toBeInTheDocument();
    expect(screen.getByText("Só quem pode ver os membros escolhe outro responsável.")).toBeInTheDocument();
    await userEvent.type(screen.getByRole("textbox", { name: "Nome" }), "Balança da filial");
    await userEvent.click(screen.getByRole("button", { name: "Cadastrar balança" }));

    await waitFor(() => expect(bodies).toEqual([{ name: "Balança da filial", responsible_user_id: ME_ID }]));
  });

  it("without member:read and without ticket:read, explains and blocks the submit", () => {
    renderPage(<ScaleCreatePage />, { membership: restrictedTo("scale:create") });

    expect(screen.getByText("Você não pode escolher o responsável. Peça a um dono da companhia.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Cadastrar balança" })).toBeDisabled();
  });

  it("becomes a searchable combobox past seven eligible members", async () => {
    serveMembers(
      Array.from({ length: 8 }, (_, index) =>
        aMember({ id: `m${index}`, user_id: `u${index}`, name: `Pessoa ${index}`, permissions: ["ticket:read"] }),
      ),
    );
    renderPage(<ScaleCreatePage />, { membership: restrictedTo("scale:create", "member:read") });

    const responsible = await screen.findByRole("combobox", { name: "Responsável" });
    expect(responsible).toHaveAttribute("aria-haspopup", "listbox");
    await userEvent.click(responsible);
    expect(await screen.findByRole("option", { name: /Pessoa 7/ })).toBeInTheDocument();
  });

  it("is forbidden without scale:create", () => {
    renderPage(<ScaleCreatePage />, { membership: restrictedTo("scale:read") });
    expect(screen.getByText("Sem permissão para ver esta página")).toBeInTheDocument();
  });
});

describe("ScaleEditPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
    serveMembers([me, ana, pedro]);
  });

  it("sends only what changed and shows the identifier for the automation", async () => {
    serveScales([aScale()]);
    const bodies = captureBody("patch");
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    expect(await screen.findByRole("heading", { level: 1, name: "Balança da matriz" })).toBeInTheDocument();
    expect(screen.getByText(SCALE_ID)).toHaveClass("font-mono");
    expect(screen.getByRole("button", { name: "Copiar o identificador da balança" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Criar chave de integração" })).toHaveAttribute(
      "href",
      "/chaves-de-integracao/nova",
    );

    const name = screen.getByRole("textbox", { name: "Nome" });
    await userEvent.clear(name);
    await userEvent.type(name, "Balança nova");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(router.push).toHaveBeenCalledWith("/balanca/balancas"));
    expect(bodies).toEqual([{ name: "Balança nova" }]);
  });

  it("marks a responsible who no longer sees the tickets", async () => {
    serveScales([aScale({ responsible_user_id: pedro.user_id, responsible_name: "Pedro Lima" })]);
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    const responsible = await screen.findByRole("combobox", { name: "Responsável" });
    await waitFor(() => expect(responsible).toHaveTextContent("Pedro Lima (não vê mais os tickets)"));
    expect(screen.getByText("Escolha outro responsável: esta pessoa não recebe mais o aviso.")).toBeInTheDocument();
  });

  it("names an ex-member as such", async () => {
    serveScales([aScale({ responsible_user_id: "gone", responsible_name: null })]);
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    const responsible = await screen.findByRole("combobox", { name: "Responsável" });
    await waitFor(() => expect(responsible).toHaveTextContent("Ex-membro"));
  });

  it("shows the conflict with a way to read the scale again", async () => {
    serveScales([aScale()]);
    server.use(
      http.patch("/scales/{id}", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro foi alterado ao mesmo tempo.")),
      ),
    );
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    const name = await screen.findByRole("textbox", { name: "Nome" });
    await userEvent.type(name, " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("O registro foi alterado ao mesmo tempo.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome" })).toHaveValue("Balança da matriz"));
  });

  it("is read-only without scale:update", async () => {
    serveScales([aScale()]);
    renderPage(<ScaleEditPage id={SCALE_ID} />, { membership: restrictedTo("scale:read") });

    expect(await screen.findByText("Você pode ver estes dados, mas não pode alterá-los.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Nome" })).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Voltar" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Remover balança" })).not.toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Criar chave de integração" })).not.toBeInTheDocument();
  });

  it("shows the not-found state for a removed scale", async () => {
    serveScales([]);
    renderPage(<ScaleEditPage id="gone" />);

    expect(await screen.findByText("Registro não encontrado")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para balanças" })).toHaveAttribute("href", "/balanca/balancas");
  });

  it("announces a scale just registered and puts the focus on its heading", async () => {
    serveScales([aScale()]);
    markScaleCreated(SCALE_ID);
    renderPage(<ScaleEditPage id={SCALE_ID} />);

    const heading = await screen.findByRole("heading", { level: 1, name: "Balança da matriz" });
    await waitFor(() => expect(heading).toHaveFocus());
    expect(screen.getByText("Balança cadastrada. O identificador está nesta página.")).toBeInTheDocument();
  });
});
