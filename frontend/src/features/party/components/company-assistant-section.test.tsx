import { useQuery } from "@tanstack/react-query";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { companyKeys } from "@/lib/account/keys";
import type { Company } from "@/lib/account/queries";
import type { AssistantConnection } from "@/lib/assistant-connections";
import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { aCompany, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import {
  ACKNOWLEDGE_ERROR,
  ACKNOWLEDGE_LABEL,
  CompanyAssistantSection,
  connectedCountText,
  disableDescription,
} from "./company-assistant-section";

const connection: AssistantConnection = {
  id: "01960000-0000-7000-8000-0000000000e1",
  client_name: "Claude",
  user_id: "01960000-0000-7000-8000-000000000001",
  scope: "read",
  created_at: "2026-10-10T12:00:00Z",
  last_used_at: null,
  revoked_at: null,
};

function serve(connections: AssistantConnection[] = [connection, { ...connection, id: "e2" }]) {
  const bodies: unknown[] = [];
  const companyHeaders: (string | null)[] = [];
  server.use(
    http.get("/assistant-connections", ({ response }) => response(200).json(pageOf(connections))),
    http.put("/company/assistant", async ({ request, response }) => {
      const body = (await request.json()) as { enabled: boolean };
      bodies.push(body);
      companyHeaders.push(request.headers.get("X-Company-Id"));
      return response(200).json({ data: aCompany({ assistant_enabled: body.enabled }) });
    }),
  );
  return { bodies, companyHeaders };
}

function SectionFromCache({ initial, isOwner }: { initial: Company; isOwner: boolean }) {
  const { data } = useQuery({
    queryKey: companyKeys.detail(initial.id),
    queryFn: () => initial,
    initialData: initial,
    staleTime: Infinity,
  });
  return <CompanyAssistantSection company={data} isOwner={isOwner} />;
}

function renderSection(company: Company, isOwner = true) {
  return renderWithProviders(<SectionFromCache initial={company} isOwner={isOwner} />);
}

describe("connected counts", () => {
  it("writes the count and the disabling text in the singular and the plural", () => {
    expect(connectedCountText(0)).toBe("Nenhum assistente conectado.");
    expect(connectedCountText(1)).toBe("1 assistente conectado.");
    expect(connectedCountText(2)).toBe("2 assistentes conectados.");
    expect(disableDescription(0, "Fazenda")).toBe("Ninguém poderá conectar o assistente até você ativar de novo.");
    expect(disableDescription(2, "Fazenda")).toMatch(/^2 assistentes conectados perdem o acesso a Fazenda na hora/);
  });
});

describe("CompanyAssistantSection", { timeout: 20_000 }, () => {
  it("lets the owner enable it only after acknowledging the notice", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const { bodies, companyHeaders } = serve();
    const { queryClient } = renderSection(aCompany({ assistant_enabled: false }));
    expect(screen.getByRole("heading", { level: 2, name: /Assistente de IA.*Desativado/ })).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: "Ativar o assistente" }));
    const dialog = screen.getByRole("dialog", { name: "Ativar o assistente de IA?" });
    expect(dialog).toHaveTextContent(
      "O cadastro, os pagamentos, a folha e o ponto dos funcionários ficam de fora: o assistente não lê nem altera. Os relatórios de gastos de meses já terminados incluem o total dos salários, sem dizer de quem. O nome de um funcionário escrito à mão num texto, ou de quem também é membro, ainda pode ir ao provedor de IA.",
    );
    expect(dialog).toHaveTextContent(
      "Um membro que trabalha em várias companhias pode conectar um só assistente a todas.",
    );
    expect(dialog).toHaveTextContent(
      `Você não pode impedir uma conexão com várias companhias, mas pode remover a ${aCompany().name} de qualquer conexão ou desativar o assistente.`,
    );
    const checkbox = within(dialog).getByRole("checkbox", { name: ACKNOWLEDGE_LABEL });
    await waitFor(() => expect(checkbox).toHaveFocus());
    expect(await seriousAxeViolations(document, { modalOpen: true })).toEqual([]);

    await userEvent.click(within(dialog).getByRole("button", { name: "Ativar o assistente" }));
    expect(within(dialog).getByRole("alert")).toHaveTextContent(ACKNOWLEDGE_ERROR);
    expect(checkbox).toHaveAccessibleDescription(ACKNOWLEDGE_ERROR);
    expect(bodies).toEqual([]);

    await userEvent.click(checkbox);
    await userEvent.click(within(dialog).getByRole("button", { name: "Ativar o assistente" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Assistente ativado."));
    expect(bodies).toEqual([{ enabled: true }]);
    expect(companyHeaders).toEqual([aCompany().id]);
    expect(queryClient.getQueryData<Company>(companyKeys.detail(aCompany().id))?.assistant_enabled).toBe(true);
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByRole("button", { name: "Desativar o assistente" })).toHaveFocus());
    success.mockRestore();
  });

  it("keeps the enable dialog open with the API's message on 403", async () => {
    serve();
    server.use(
      http.put("/company/assistant", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderSection(aCompany({ assistant_enabled: false }));
    await userEvent.click(screen.getByRole("button", { name: "Ativar o assistente" }));
    const dialog = screen.getByRole("dialog");
    await userEvent.click(within(dialog).getByRole("checkbox"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Ativar o assistente" }));
    expect(await within(dialog).findByText("Você não tem permissão para esta ação.")).toBeInTheDocument();
  });

  it("shows the owner how many are connected and disables after confirming", async () => {
    const success = vi.spyOn(notify, "success").mockReturnValue("t");
    const { bodies } = serve();
    renderSection(aCompany({ assistant_enabled: true }));
    expect(screen.getByRole("heading", { level: 2, name: /Assistente de IA.*Ativado/ })).toBeInTheDocument();
    expect(await screen.findByText(/2 assistentes conectados\./)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver assistentes conectados" })).toHaveAttribute("href", "/assistentes");
    expect(await seriousAxeViolations()).toEqual([]);
    await userEvent.click(screen.getByRole("button", { name: "Desativar o assistente" }));
    const dialog = screen.getByRole("alertdialog", { name: "Desativar o assistente?" });
    expect(dialog).toHaveTextContent(disableDescription(2, aCompany().name));
    await userEvent.click(within(dialog).getByRole("button", { name: "Desativar" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Assistente desativado."));
    expect(bodies).toEqual([{ enabled: false }]);
    success.mockRestore();
  });

  it("shows a member the state without the buttons or the count", async () => {
    const calls = vi.fn();
    server.use(http.get("/assistant-connections", () => calls() as never));
    renderSection(aCompany({ assistant_enabled: true }), false);
    expect(screen.getByText("Só o dono pode ativar ou desativar.")).toBeInTheDocument();
    expect(screen.queryByRole("button")).not.toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ver assistentes conectados" })).toBeInTheDocument();
    expect(calls).not.toHaveBeenCalled();
    expect(await seriousAxeViolations()).toEqual([]);
  });
});
