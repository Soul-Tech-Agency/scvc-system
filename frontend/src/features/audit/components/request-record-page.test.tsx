import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { APP_NAME } from "@/lib/brand";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { restrictedTo } from "@/test/render";

import { aRequestRecord, renderPage, serveMe, serveRequestRecord } from "../test/helpers";
import { RequestRecordPage } from "./request-record-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("RequestRecordPage", () => {
  beforeEach(() => {
    resetNavigation();
    serveMe();
  });

  it("shows the request, its result, and where it came from", async () => {
    serveRequestRecord(aRequestRecord());
    renderPage(<RequestRecordPage id="rr1" />);

    expect(await screen.findByRole("heading", { level: 1, name: "Consulta de /partners" })).toBeInTheDocument();
    await waitFor(() => expect(document.title).toBe(`Consulta de /partners · ${APP_NAME}`));
    const trail = screen.getByRole("navigation", { name: "Trilha de navegação" });
    expect(within(trail).getByRole("link", { name: "Registro de requisições" })).toHaveAttribute(
      "href",
      "/auditoria/requisicoes",
    );
    expect(trail).toHaveTextContent("Consulta");
    expect(screen.getAllByText("Concluída 200")[0]).toBeInTheDocument();

    const request = screen.getByRole("region", { name: "O pedido" });
    expect(request).toHaveTextContent("Quando14/10/2026 14:31:02");
    expect(request).toHaveTextContent("Quem fezAna Souza");
    expect(request).toHaveTextContent("TipoConsulta (GET)");
    expect(request).toHaveTextContent("Rota/partners");
    expect(request).toHaveTextContent("Página: 2 · Linhas por página: 20 · Busca: não guardado");

    const result = screen.getByRole("region", { name: "O resultado" });
    expect(result).toHaveTextContent("ResultadoConcluída (200)");
    expect(result).toHaveTextContent("Duração42 ms");

    const origin = screen.getByRole("region", { name: "De onde veio" });
    expect(origin).toHaveTextContent("Endereço de IP177.12.0.1");
    expect(within(origin).getByText("Chrome em Windows")).toHaveAttribute(
      "title",
      expect.stringContaining("Mozilla/5.0"),
    );
    expect(screen.queryByRole("region", { name: "Relacionado" })).toBeNull();
  });

  it("leads to the changes of a request that is not a read", async () => {
    serveRequestRecord(aRequestRecord({ method: "PATCH", route: "/partners/{id}", status: 422, params: {} }));
    renderPage(<RequestRecordPage id="rr1" />);

    expect(
      await screen.findByRole("heading", { level: 1, name: "Alteração de /partners/{id}" }),
    ).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "O pedido" })).toHaveTextContent("Parâmetros—não informado");
    expect(screen.getByRole("region", { name: "O resultado" })).toHaveTextContent(
      "ResultadoDados recusados (422)",
    );
    expect(
      screen.getByRole("link", { name: "Ver as alterações feitas por esta requisição" }),
    ).toHaveAttribute("href", "/auditoria/alteracoes?requisicao=rq1&periodo=personalizado&de=2026-10-07&ate=2026-10-21");
  });

  it("hides the link to the changes from who may not read them", async () => {
    serveRequestRecord(aRequestRecord({ method: "POST" }));
    renderPage(<RequestRecordPage id="rr1" />, { membership: restrictedTo("request_record:read") });

    expect(await screen.findByRole("heading", { level: 1, name: "Envio de /partners" })).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: /alterações feitas/ })).toBeNull();
  });

  it("shows anonymized and unknown origins as text", async () => {
    serveRequestRecord(
      aRequestRecord({ ip: null, user_agent: null, anonymized_at: "2026-10-15T12:00:00Z" }),
    );
    const { unmount } = renderPage(<RequestRecordPage id="rr1" />);
    const origin = await screen.findByRole("region", { name: "De onde veio" });
    expect(origin).toHaveTextContent("Endereço de IPAnonimizado");
    expect(origin).toHaveTextContent("DispositivoAnonimizado");
    unmount();

    serveRequestRecord(aRequestRecord({ ip: null, user_agent: "curl/8.0" }));
    renderPage(<RequestRecordPage id="rr1" />);
    const plain = await screen.findByRole("region", { name: "De onde veio" });
    expect(plain).toHaveTextContent("Endereço de IP—não informado");
    expect(plain).toHaveTextContent("DispositivoDispositivo desconhecido");
  });

  it("shows the not-found state", async () => {
    serveRequestRecord(null);
    renderPage(<RequestRecordPage id="x" />);

    expect(await screen.findByRole("heading", { name: "Registro não encontrado" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Voltar para o registro de requisições" })).toHaveAttribute(
      "href",
      "/auditoria/requisicoes",
    );
  });

  it("shows the API's error with a retry", async () => {
    let calls = 0;
    server.use(
      http.get("/request-records/{id}", ({ response }) => {
        calls += 1;
        return calls === 1
          ? response(400).json(errorBody("bad_request", "Identificador inválido."))
          : response(200).json({ data: aRequestRecord() });
      }),
    );
    renderPage(<RequestRecordPage id="rr1" />);

    expect(await screen.findByText("Identificador inválido.")).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));
    expect(await screen.findByRole("heading", { level: 1, name: "Consulta de /partners" })).toBeInTheDocument();
  });

  it("shows the forbidden state without the permission or on a 403", async () => {
    const { unmount } = renderPage(<RequestRecordPage id="rr1" />, {
      membership: restrictedTo("change_record:read"),
    });
    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    unmount();

    server.use(
      http.get("/request-records/{id}", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<RequestRecordPage id="rr1" />, { membership: restrictedTo("request_record:read") });
    expect(
      await screen.findByRole("heading", { name: "Sem permissão para ver esta página" }),
    ).toBeInTheDocument();
  });
});
