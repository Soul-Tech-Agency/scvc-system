import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aFiscalProfile } from "../test/factories";
import { lastBody, renderPage } from "../test/helpers";
import { serveProfile } from "../test/serve-profile";
import { ProfilePage } from "./profile-page";

vi.mock("../lib/production-issuing", () => ({ PRODUCTION_ISSUING_OPEN: true }));

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

function gate() {
  let open: () => void = () => undefined;
  const promise = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { promise, open };
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("ProfilePage loading and errors", () => {
  it("shows the real title with a skeleton while the profile loads", async () => {
    const hold = gate();
    server.use(
      http.get("/fiscal-profile", async ({ response }) => {
        await hold.promise;
        return response(200).json({ data: aFiscalProfile() });
      }),
      http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } })),
    );
    renderPage(<ProfilePage />);

    expect(screen.getByRole("heading", { level: 1, name: "Perfil fiscal" })).toBeInTheDocument();
    expect(screen.getByText("Os dados com que a companhia emite notas fiscais.")).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveAttribute("aria-busy", "true");
    expect(screen.queryByRole("region", { name: /Situação/ })).toBeNull();
    hold.open();
    expect(await screen.findByRole("region", { name: /Situação/ })).toBeInTheDocument();
  });

  it("shows the API's message with Tentar de novo, then loads on retry", async () => {
    let fail = true;
    server.use(
      http.get("/fiscal-profile", ({ response }) =>
        fail
          ? response(502).json(errorBody("gateway_error", "Não foi possível ler os dados da companhia."))
          : response(200).json({ data: aFiscalProfile() }),
      ),
      http.get("/invoices", ({ response }) => response(200).json({ data: [], meta: { page: 1, per_page: 1, total: 0 } })),
    );
    renderPage(<ProfilePage />);

    expect(await screen.findByText("Não foi possível ler os dados da companhia.")).toBeInTheDocument();
    expect(screen.queryByRole("textbox", { name: "Razão social" })).toBeNull();
    fail = false;
    await userEvent.click(screen.getByRole("button", { name: "Tentar de novo" }));

    expect(await screen.findByRole("textbox", { name: "Razão social" })).toHaveValue("Cerealista Boa Safra Ltda");
  });

  it("shows ForbiddenState when the API refuses the profile with 403", async () => {
    server.use(
      http.get("/fiscal-profile", ({ response }) =>
        response(403).json(errorBody("forbidden", "Você não tem permissão para esta ação.")),
      ),
    );
    renderPage(<ProfilePage />);

    expect(await screen.findByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("never asks for the profile when the member is not an owner", () => {
    let asked = false;
    server.use(
      http.get("/fiscal-profile", ({ response }) => {
        asked = true;
        return response(200).json({ data: aFiscalProfile() });
      }),
    );
    renderPage(<ProfilePage />, { membership: restrictedTo("invoice:read", "tax_rule:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
    expect(asked).toBe(false);
  });
});

describe("ProfilePage certificate section", () => {
  it("shows the expiry date on the Brasília calendar, not on UTC's", async () => {
    serveProfile(aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2099-07-01T01:00:00Z" } }));
    renderPage(<ProfilePage />);

    expect(await screen.findByText("30/06/2099")).toBeInTheDocument();
    expect(screen.getByText("Válido")).toBeInTheDocument();
  });

  it("says Vence amanhã and Vence hoje without changing the status block", async () => {
    const { set } = serveProfile(
      aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2026-10-17T20:00:00Z" } }),
    );
    const view = renderPage(<ProfilePage />);

    expect(await screen.findByText("Vence amanhã")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Situação: Pronto para emitir notas de teste" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Passar para produção" })).toBeEnabled();
    view.unmount();

    set(aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2026-10-16T22:00:00Z" } }));
    renderPage(<ProfilePage />);

    expect(await screen.findByText("Vence hoje")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Situação: Pronto para emitir notas de teste" })).toBeInTheDocument();
  });

  it("counts a certificate that expired earlier today as expired", async () => {
    serveProfile(aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2026-10-16T14:59:59Z" } }));
    renderPage(<ProfilePage />);

    expect(await screen.findByRole("region", { name: "Situação: O certificado digital venceu" })).toHaveTextContent(
      "Venceu em 16/10/2026. Envie um novo para voltar a emitir notas.",
    );
    expect(screen.getByText("Vencido")).toBeInTheDocument();
  });

  it("never shows the file or the password, only the holder and the date", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const section = (await screen.findByRole("heading", { name: "Certificado digital" })).closest("section");
    expect(section).not.toBeNull();
    expect(section).toHaveTextContent("Titular");
    expect(section).toHaveTextContent("Vence em");
    expect(section).toHaveTextContent("O arquivo e a senha ficam guardados com criptografia e não aparecem em nenhuma tela.");
    expect(within(section as HTMLElement).queryByLabelText(/senha/i)).toBeNull();
  });
});

describe("ProfilePage environment section", () => {
  it("shows production with its sentence and no way back", async () => {
    serveProfile(aFiscalProfile({ environment: "production" }));
    renderPage(<ProfilePage />);

    expect(await screen.findByRole("region", { name: "Situação: Emissão em produção ainda não liberada" })).toHaveTextContent(
      "A emissão real ainda não está disponível, e em produção nenhuma nota sai. As notas de teste são emitidas em homologação.",
    );
    const section = screen.getByRole("heading", { name: "Ambiente das notas" }).closest("section") as HTMLElement;
    expect(section).toHaveTextContent("Produção");
    expect(section).toHaveTextContent("As notas vão para a SEFAZ de produção e têm valor fiscal.");
    expect(within(section).queryByRole("button")).toBeNull();
  });

  it("shows homologation with its explanation and the production button", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const section = (await screen.findByRole("heading", { name: "Ambiente das notas" })).closest("section") as HTMLElement;
    expect(section).toHaveTextContent("Ambiente atual");
    expect(section).toHaveTextContent("Homologação");
    expect(section).toHaveTextContent(
      "As notas vão para o ambiente de testes da SEFAZ e não têm valor fiscal. Antes de passar para produção, preencha as regras fiscais com o seu contador.",
    );
    expect(within(section).getByRole("button", { name: "Passar para produção" })).toBeEnabled();
  });
});

describe("ProductionDialog", () => {
  it("closes on Cancelar without calling the API and asks again from scratch", async () => {
    serveProfile(aFiscalProfile({ next_production_number: 1 }));
    let called = false;
    server.use(
      http.post("/fiscal-profile/environment", ({ response }) => {
        called = true;
        return response(200).json({ data: aFiscalProfile({ environment: "production" }) });
      }),
    );
    renderPage(<ProfilePage />);

    const opener = await screen.findByRole("button", { name: "Passar para produção" });
    await userEvent.click(opener);
    let dialog = await screen.findByRole("alertdialog", { name: "Passar a emitir notas com valor fiscal?" });
    expect(dialog).toHaveTextContent(
      "A partir de agora, cada nota emitida vale de verdade e vai para a SEFAZ de produção. Antes de continuar, confira as regras fiscais com o seu contador.",
    );
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Para confirmar, digite PRODUÇÃO" }), "producao");
    await userEvent.click(within(dialog).getByRole("button", { name: "Cancelar" }));

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(called).toBe(false);
    await waitFor(() => expect(opener).toHaveFocus());
    await userEvent.click(opener);
    dialog = await screen.findByRole("alertdialog");
    expect(within(dialog).getByRole("textbox", { name: "Para confirmar, digite PRODUÇÃO" })).toHaveValue("");
    expect(within(dialog).getByRole("button", { name: "Passar para produção" })).toBeDisabled();
  });

  it("closes on Escape with no question", async () => {
    serveProfile(aFiscalProfile({ next_production_number: 1 }));
    renderPage(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Passar para produção" }));
    await screen.findByRole("alertdialog");
    await userEvent.keyboard("{Escape}");

    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  });

  it("does not accept a word that only looks like the one asked", async () => {
    serveProfile(aFiscalProfile({ next_production_number: 1 }));
    renderPage(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Passar para produção" }));
    const dialog = await screen.findByRole("alertdialog");
    const field = within(dialog).getByRole("textbox", { name: "Para confirmar, digite PRODUÇÃO" });
    const confirm = within(dialog).getByRole("button", { name: "Passar para produção" });
    await userEvent.type(field, "produ");
    expect(confirm).toBeDisabled();
    await userEvent.clear(field);
    await userEvent.type(field, "homologacao");
    expect(confirm).toBeDisabled();
    await userEvent.clear(field);
    await userEvent.type(field, "PRODUÇÃO");
    expect(confirm).toBeEnabled();
  });

  it("confirms with Enter, shows Alterando… while it runs, and sends the environment", async () => {
    const success = vi.spyOn(notify, "success");
    const { set } = serveProfile(aFiscalProfile({ next_production_number: 1 }));
    const hold = gate();
    let sent: unknown = null;
    server.use(
      http.post("/fiscal-profile/environment", async ({ request, response }) => {
        sent = await request.json();
        await hold.promise;
        set(aFiscalProfile({ environment: "production" }));
        return response(200).json({ data: aFiscalProfile({ environment: "production" }) });
      }),
    );
    renderPage(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Passar para produção" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Para confirmar, digite PRODUÇÃO" }), "Produção{Enter}");

    const pending = await within(dialog).findByRole("button", { name: "Alterando…" });
    expect(pending).toBeDisabled();
    expect(within(dialog).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    await userEvent.keyboard("{Escape}");
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    hold.open();

    await waitFor(() => expect(success).toHaveBeenCalledWith("Ambiente alterado para produção."));
    expect(sent).toEqual({ environment: "production" });
    await waitFor(() => expect(screen.getByRole("heading", { name: "Ambiente das notas" })).toHaveFocus());
    expect(screen.getByText("Ambiente: Produção.")).toBeInTheDocument();
  });

  it("keeps the dialog open with a toast when another error comes back", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile({ next_production_number: 1 }));
    server.use(
      http.post("/fiscal-profile/environment", ({ response }) =>
        response(502).json(errorBody("gateway_error", "Não foi possível ler os dados da companhia.")),
      ),
    );
    renderPage(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Passar para produção" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox"), "producao");
    await userEvent.click(within(dialog).getByRole("button", { name: "Passar para produção" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Não foi possível ler os dados da companhia."));
    expect(screen.getByRole("alertdialog")).toBeInTheDocument();
    expect(within(dialog).getByRole("textbox")).toHaveValue("producao");
    expect(within(dialog).queryByRole("alert")).toBeNull();
  });

  it("reads the profile again after fiscal_profile_incomplete and shows the new situation", async () => {
    const { set } = serveProfile(aFiscalProfile({ next_production_number: 1 }));
    server.use(
      http.post("/fiscal-profile/environment", ({ response }) => {
        set(aFiscalProfile({ certificate: null, next_production_number: 1 }));
        return response(422).json(
          errorBody(
            "fiscal_profile_incomplete",
            "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.",
          ),
        );
      }),
    );
    renderPage(<ProfilePage />);

    await userEvent.click(await screen.findByRole("button", { name: "Passar para produção" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox"), "producao");
    await userEvent.click(within(dialog).getByRole("button", { name: "Passar para produção" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.",
    );
    expect(await screen.findByText("Falta o certificado digital", { selector: "h2" })).toBeInTheDocument();
  });
});

describe("IssuerForm states", () => {
  it("keeps what was typed and shows the network toast when saving fails", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile());
    server.use(http.patch("/fiscal-profile", () => Response.error()));
    renderPage(<ProfilePage />);

    const street = await screen.findByRole("textbox", { name: "Rua" });
    await userEvent.clear(street);
    await userEvent.type(street, "Avenida Nova");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() =>
      expect(error).toHaveBeenCalledWith("Sem conexão com o servidor. Confira a internet e tente de novo."),
    );
    expect(screen.getByRole("textbox", { name: "Rua" })).toHaveValue("Avenida Nova");
    expect(screen.getByRole("button", { name: "Salvar" })).toBeEnabled();
  });

  it("shows the API's message in a toast when the company's document cannot be read", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile());
    server.use(
      http.patch("/fiscal-profile", ({ response }) =>
        response(502).json(errorBody("gateway_error", "Não foi possível ler o cadastro da companhia.")),
      ),
    );
    renderPage(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Rua" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Não foi possível ler o cadastro da companhia."));
    expect(screen.getByRole("textbox", { name: "Rua" })).toHaveValue("Rua das Flores 2");
  });

  it("shows a not_found of the save as an alert", async () => {
    serveProfile(aFiscalProfile());
    server.use(
      http.patch("/fiscal-profile", ({ response }) =>
        response(404).json(errorBody("not_found", "A companhia não foi encontrada.")),
      ),
    );
    renderPage(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Rua" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByRole("alert")).toHaveTextContent("A companhia não foi encontrada.");
  });

  it("disables the section and says Salvando… while it saves", async () => {
    serveProfile(aFiscalProfile());
    const hold = gate();
    server.use(
      http.patch("/fiscal-profile", async ({ response }) => {
        await hold.promise;
        return response(200).json({ data: aFiscalProfile({ legal_name: "Outro Nome Ltda" }) });
      }),
    );
    renderPage(<ProfilePage />);

    const name = await screen.findByRole("textbox", { name: "Razão social" });
    await userEvent.clear(name);
    await userEvent.type(name, "Outro Nome Ltda");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByRole("button", { name: "Salvando…" })).toBeDisabled();
    expect(name).toBeDisabled();
    expect(screen.getByRole("textbox", { name: "Rua" })).toBeDisabled();
    hold.open();
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Razão social" })).toBeEnabled());
  });

  it("validates the series and the last numbers with the approved ranges", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    await userEvent.clear(series);
    await userEvent.type(series, "890");
    const production = within(screen.getByRole("group", { name: "Produção" })).getByRole("textbox", {
      name: "Número da última nota emitida nesta série",
    });
    await userEvent.type(production, "999999999");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Informe uma série de 0 a 889.")).toBeInTheDocument();
    expect(series).toHaveFocus();
    expect(production).toHaveAccessibleDescription(expect.stringContaining("Informe um número de 0 a 999.999.998."));
    expect(production).toHaveAttribute("aria-invalid", "true");

    await userEvent.clear(series);
    await userEvent.type(series, "889");
    await userEvent.tab();
    expect(screen.queryByText("Informe uma série de 0 a 889.")).toBeNull();
  });

  it("shows the saved values with their masks and the address in its fields", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    expect(await screen.findByRole("textbox", { name: "CEP" })).toHaveValue("18000-000");
    expect(screen.getByRole("textbox", { name: "Rua" })).toHaveValue("Rua das Flores");
    expect(screen.getByRole("textbox", { name: "Número" })).toHaveValue("100");
    expect(screen.getByRole("textbox", { name: "Bairro" })).toHaveValue("Centro");
    expect(screen.getByRole("combobox", { name: "Município" })).toHaveTextContent("Sorocaba");
    expect(screen.getByRole("combobox", { name: "Regime tributário" })).toHaveTextContent("Regime normal");
    expect(screen.getByText("11.222.333/0001-81")).toBeInTheDocument();
    expect(screen.getByText("CNPJ do emitente")).toBeInTheDocument();
  });

  it("limits both names to 60 characters", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    expect(await screen.findByRole("textbox", { name: "Razão social" })).toHaveAttribute("maxlength", "60");
    expect(screen.getByRole("textbox", { name: "Nome fantasia (opcional)" })).toHaveAttribute("maxlength", "60");
  });

  it("shows the series with no hint and each last number with the next note", async () => {
    serveProfile(aFiscalProfile());
    renderPage(<ProfilePage />);

    const series = await screen.findByRole("textbox", { name: "Série" });
    expect(series).toHaveValue("1");
    expect(series).not.toHaveAttribute("aria-required");
    expect(screen.queryByText("Quase sempre é 1.")).toBeNull();
    const homologation = within(screen.getByRole("group", { name: "Homologação" })).getByRole("textbox", {
      name: "Número da última nota emitida nesta série",
    });
    expect(homologation).toHaveValue("12");
    expect(homologation).toHaveAccessibleDescription("A próxima nota será a nº 13.");
  });

  it("does not send a number after the first note of its environment", async () => {
    const { record } = serveProfile(aFiscalProfile({ next_number_locked: true, next_production_number: 50 }));
    renderPage(<ProfilePage />);

    await screen.findByText("Próximo número: 13");
    await userEvent.type(screen.getByRole("textbox", { name: "Rua" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(record.bodies).toHaveLength(1));
    expect(lastBody(record)).not.toHaveProperty("last_homologation_number");
    expect(lastBody(record)).not.toHaveProperty("last_production_number");
    expect(lastBody(record)).not.toHaveProperty("series");
  });

  it("sends the trade name only when it was typed on the first save", async () => {
    const { record } = serveProfile(null);
    renderPage(<ProfilePage />);

    await userEvent.type(await screen.findByRole("textbox", { name: "Razão social" }), "Cerealista");
    await userEvent.type(screen.getByRole("textbox", { name: "Nome fantasia (opcional)" }), "Boa Safra");
    await userEvent.type(screen.getByRole("textbox", { name: "Inscrição estadual" }), "123");
    await userEvent.click(screen.getByRole("combobox", { name: "Regime tributário" }));
    await userEvent.click(await screen.findByRole("option", { name: "MEI" }));
    await userEvent.type(screen.getByRole("textbox", { name: "CEP" }), "18000000");
    await userEvent.type(screen.getByRole("textbox", { name: "Rua" }), "Rua das Flores");
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "100");
    await userEvent.type(screen.getByRole("textbox", { name: "Bairro" }), "Centro");
    await userEvent.click(screen.getByRole("combobox", { name: "UF" }));
    await userEvent.click(await screen.findByRole("option", { name: /SP/ }));
    await userEvent.click(screen.getByRole("button", { name: "Digitar o município e o código" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Município" }), "Sorocaba");
    await userEvent.type(screen.getByRole("textbox", { name: "Código IBGE do município" }), "3552205");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(record.bodies).toHaveLength(1));
    expect(lastBody(record)).toMatchObject({ trade_name: "Boa Safra", tax_regime: "mei" });
  });

  it("updates the status block and the two sections right after the first save", async () => {
    const success = vi.spyOn(notify, "success");
    serveProfile(null);
    renderPage(<ProfilePage />);

    await screen.findByRole("region", { name: "Situação: Perfil fiscal ainda não preenchido" });
    expect(screen.getAllByText("Salve os dados do emitente primeiro.")).toHaveLength(2);
    await userEvent.type(screen.getByRole("textbox", { name: "Razão social" }), "Cerealista");
    await userEvent.type(screen.getByRole("textbox", { name: "Inscrição estadual" }), "123");
    await userEvent.click(screen.getByRole("combobox", { name: "Regime tributário" }));
    await userEvent.click(await screen.findByRole("option", { name: "Simples Nacional" }));
    await userEvent.type(screen.getByRole("textbox", { name: "CEP" }), "18000000");
    await userEvent.type(screen.getByRole("textbox", { name: "Rua" }), "Rua das Flores");
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "100");
    await userEvent.type(screen.getByRole("textbox", { name: "Bairro" }), "Centro");
    await userEvent.click(screen.getByRole("combobox", { name: "UF" }));
    await userEvent.click(await screen.findByRole("option", { name: /SP/ }));
    await userEvent.click(screen.getByRole("button", { name: "Digitar o município e o código" }));
    await userEvent.type(screen.getByRole("textbox", { name: "Município" }), "Sorocaba");
    await userEvent.type(screen.getByRole("textbox", { name: "Código IBGE do município" }), "3552205");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Perfil fiscal salvo."));
    const status = await screen.findByRole("region", { name: "Situação: Falta o certificado digital" });
    expect(within(status).getByRole("button", { name: "Enviar certificado" })).toBeInTheDocument();
    expect(screen.getByText("Nenhum certificado enviado.")).toBeInTheDocument();
    expect(screen.queryByText("Salve os dados do emitente primeiro.")).toBeNull();
    expect(screen.getByRole("button", { name: "Passar para produção" })).toBeDisabled();
  });
});
