import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aFiscalProfile } from "../test/factories";
import { renderPage } from "../test/helpers";
import { serveProfile } from "../test/serve-profile";
import { ProfilePage } from "./profile-page";

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

const CLOSED = "A emissão em produção ainda não está liberada neste sistema.";

async function environmentSection() {
  return (await screen.findByRole("heading", { name: "Ambiente das notas" })).closest("section") as HTMLElement;
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("ProfilePage while production issuing is closed", () => {
  it.each([
    ["a ready profile", aFiscalProfile({ next_production_number: 1235 })],
    ["a profile without a certificate", aFiscalProfile({ certificate: null })],
  ])("disables Passar para produção for %s and says why", async (_, profile) => {
    serveProfile(profile);
    renderPage(<ProfilePage />);

    const button = await screen.findByRole("button", { name: "Passar para produção" });
    expect(button).toBeDisabled();
    expect(button).toHaveAccessibleDescription(CLOSED);
    expect(screen.getByText(CLOSED)).toBeVisible();
  });

  it("never says that the notes of a profile in production have fiscal value", async () => {
    serveProfile(aFiscalProfile({ environment: "production" }));
    renderPage(<ProfilePage />);

    expect(await environmentSection()).toHaveTextContent(
      "Nenhuma nota sai em produção, porque a emissão ainda não está liberada neste sistema.",
    );
    expect(document.body).not.toHaveTextContent("têm valor fiscal");
    expect(screen.queryByRole("button", { name: "Passar para produção" })).toBeNull();
  });

  it("takes a profile in production back to homologation after the confirmation", async () => {
    const success = vi.spyOn(notify, "success");
    const { set } = serveProfile(aFiscalProfile({ environment: "production" }));
    let sent: unknown = null;
    server.use(
      http.post("/fiscal-profile/environment", async ({ request, response }) => {
        sent = await request.json();
        set(aFiscalProfile());
        return response(200).json({ data: aFiscalProfile() });
      }),
    );
    renderPage(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Voltar para homologação" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Voltar para homologação?" });
    expect(dialog).toHaveTextContent("As notas já emitidas em produção não mudam.");
    expect(sent).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Voltar para homologação" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Ambiente alterado para homologação."));
    expect(sent).toEqual({ environment: "homologation" });
    expect(await screen.findByRole("region", { name: "Situação: Pronto para emitir notas de teste" })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole("heading", { name: "Ambiente das notas" })).toHaveFocus());
    expect(screen.getByText("Ambiente: Homologação.")).toBeInTheDocument();
  });

  it("stays in production when the way back is cancelled", async () => {
    serveProfile(aFiscalProfile({ environment: "production" }));
    let called = false;
    server.use(
      http.post("/fiscal-profile/environment", ({ response }) => {
        called = true;
        return response(200).json({ data: aFiscalProfile() });
      }),
    );
    renderPage(<ProfilePage />);

    const opener = await screen.findByRole("button", { name: "Voltar para homologação" });
    await userEvent.click(opener);
    await userEvent.click(within(await screen.findByRole("alertdialog")).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    await waitFor(() => expect(opener).toHaveFocus());
    expect(called).toBe(false);
  });
});

describe("ProfilePage for a member with fiscal_profile:read", () => {
  const reader = restrictedTo("fiscal_profile:read");

  it("shows the data and nothing to change", async () => {
    serveProfile(aFiscalProfile({ next_production_number: 4501 }));
    renderPage(<ProfilePage />, { membership: reader, searchParams: "?certificado=enviar" });

    expect(await screen.findByText("Você pode ver estes dados, mas só um dono pode alterá-los.")).toBeInTheDocument();
    for (const text of [
      "11.222.333/0001-81",
      "Cerealista Boa Safra Ltda",
      "123456789",
      "Regime normal",
      "Boleto",
      "Rua das Flores",
      "Sorocaba",
      "13",
      "4.501",
      "BOA SAFRA LTDA:11222333000181",
      "30/06/2099",
    ]) {
      expect(screen.getByText(text)).toBeInTheDocument();
    }
    expect(screen.queryByRole("textbox")).toBeNull();
    expect(screen.queryByRole("combobox")).toBeNull();
    expect(screen.queryByRole("button")).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("offers no way back to a reader of a profile in production", async () => {
    serveProfile(aFiscalProfile({ environment: "production" }));
    renderPage(<ProfilePage />, { membership: reader });

    expect(within(await environmentSection()).queryByRole("button")).toBeNull();
  });

  it("says that only an owner fills an empty profile, without the form", async () => {
    server.use(
      http.get("/fiscal-profile", ({ response }) =>
        response(404).json(errorBody("not_found", "Registro não encontrado.")),
      ),
    );
    renderPage(<ProfilePage />, { membership: reader });

    expect(
      await screen.findByText("O perfil fiscal ainda não foi preenchido. Só um dono pode preencher."),
    ).toBeInTheDocument();
    expect(screen.queryByRole("textbox")).toBeNull();
  });
});
