import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { renderWithProviders } from "@/test/render";

import { CompanyAssistantSection } from "./company-assistant-section";

describe("CompanyAssistantSection (QA)", { timeout: 20_000 }, () => {
  it("keeps the disable confirmation open with the API's message on 409", async () => {
    server.use(
      http.get("/assistant-connections", ({ response }) => response(200).json(pageOf([]))),
      http.put("/company/assistant", ({ response }) =>
        response(409).json(errorBody("conflict", "A companhia mudou. Recarregue a página.")),
      ),
    );
    renderWithProviders(<CompanyAssistantSection company={aCompany({ assistant_enabled: true })} isOwner />);
    await userEvent.click(screen.getByRole("button", { name: "Desativar o assistente" }));
    const dialog = screen.getByRole("alertdialog", { name: "Desativar o assistente?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Desativar" }));
    expect(await within(dialog).findByText("A companhia mudou. Recarregue a página.")).toBeInTheDocument();
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
  });

  it("returns focus to Ativar when the enable dialog is cancelled", async () => {
    server.use(http.get("/assistant-connections", ({ response }) => response(200).json(pageOf([]))));
    renderWithProviders(<CompanyAssistantSection company={aCompany({ assistant_enabled: false })} isOwner />);
    await userEvent.click(screen.getByRole("button", { name: "Ativar o assistente" }));
    const dialog = screen.getByRole("dialog", { name: "Ativar o assistente de IA?" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Ativar o assistente" })).toHaveFocus();
  });

  it("shows a 429 on enabling in a toast and keeps the dialog open", async () => {
    const error = vi.spyOn(notify, "error").mockReturnValue("t");
    server.use(
      http.put("/company/assistant", ({ response }) =>
        response.untyped(
          HttpResponse.json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto."), { status: 429 }),
        ),
      ),
    );
    renderWithProviders(<CompanyAssistantSection company={aCompany({ assistant_enabled: false })} isOwner />);
    await userEvent.click(screen.getByRole("button", { name: "Ativar o assistente" }));
    const dialog = screen.getByRole("dialog", { name: "Ativar o assistente de IA?" });
    await userEvent.click(within(dialog).getByRole("checkbox"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Ativar o assistente" }));
    await waitFor(() => expect(error).toHaveBeenCalledWith("Muitas tentativas. Aguarde um minuto."));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
    error.mockRestore();
  });
});
