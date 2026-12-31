import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { aCompany, errorBody } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { restrictedTo } from "@/test/render";

import { aFiscalProfile } from "../test/factories";
import { renderPage, served, lastBody, type Served } from "../test/helpers";
import { ProfilePage } from "./profile-page";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

vi.mock("../lib/production-issuing", () => ({ PRODUCTION_ISSUING_OPEN: true }));

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

type Profile = ReturnType<typeof aFiscalProfile>;

function serveProfile(initial: Profile | null) {
  let current = initial;
  const record: Served & { certificates: FormData[] } = { ...served(), certificates: [] };
  server.use(
    http.get("/fiscal-profile", ({ response }) =>
      current
        ? response(200).json({ data: current })
        : response(404).json(errorBody("not_found", "Registro não encontrado.")),
    ),
    http.patch("/fiscal-profile", async ({ request, response }) => {
      const body = await request.json();
      record.bodies.push(body);
      current = { ...(current ?? aFiscalProfile({ certificate: null })), ...body } as Profile;
      return response(200).json({ data: current });
    }),
  );
  return {
    record,
    set: (next: Profile | null) => {
      current = next;
    },
  };
}

function ownerPage(searchParams = "") {
  return renderPage(<ProfilePage />, { searchParams });
}

beforeEach(() => {
  vi.useFakeTimers({ toFake: ["Date"] });
  vi.setSystemTime(new Date("2026-10-16T15:00:00Z"));
});

afterEach(() => vi.useRealTimers());

describe("ProfilePage", () => {
  it("shows ForbiddenState to a member who is not an owner", () => {
    renderPage(<ProfilePage />, { membership: restrictedTo("invoice:read") });

    expect(screen.getByRole("heading", { name: "Sem permissão para ver esta página" })).toBeInTheDocument();
  });

  it("shows the empty form and what is missing when there is no profile yet", async () => {
    serveProfile(null);
    ownerPage();

    const status = await screen.findByRole("region", { name: "Situação: Perfil fiscal ainda não preenchido" });
    expect(status).toHaveTextContent("Os dados do emitente.");
    expect(status).toHaveTextContent("O certificado digital.");
    expect(screen.getByText("11.222.333/0001-81")).toBeInTheDocument();
    expect(screen.getByText("Vem do cadastro da companhia.")).toBeInTheDocument();
    expect(screen.getAllByText("Salve os dados do emitente primeiro.")).toHaveLength(2);
    expect(screen.queryByRole("button", { name: "Enviar certificado" })).toBeNull();
    expect(screen.getByRole("textbox", { name: "Série" })).toHaveValue("");
  });

  it("validates the issuer data before the first save", async () => {
    serveProfile(null);
    ownerPage();

    await userEvent.type(await screen.findByRole("textbox", { name: "Razão social" }), " ");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Informe a razão social.")).toBeInTheDocument();
    expect(screen.getByText("Informe a inscrição estadual. Use só números.")).toBeInTheDocument();
    expect(screen.getByText("Escolha o regime tributário.")).toBeInTheDocument();
    expect(screen.getByText("Informe o CEP.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Razão social" })).toHaveFocus();
  });

  it("creates the profile with the whole form and says so", async () => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveProfile(null);
    ownerPage();

    await userEvent.type(await screen.findByRole("textbox", { name: "Razão social" }), "Cerealista Boa Safra Ltda");
    await userEvent.type(screen.getByRole("textbox", { name: "Inscrição estadual" }), "12a3");
    expect(screen.getByRole("textbox", { name: "Inscrição estadual" })).toHaveValue("123");
    await userEvent.click(screen.getByRole("combobox", { name: "Regime tributário" }));
    await userEvent.click(await screen.findByRole("option", { name: "Regime normal" }));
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
    expect(lastBody(record)).toEqual({
      legal_name: "Cerealista Boa Safra Ltda",
      state_registration: "123",
      tax_regime: "normal",
      address: {
        zip: "18000000",
        street: "Rua das Flores",
        number: "100",
        complement: null,
        district: "Centro",
        state: "SP",
        city: "Sorocaba",
        city_code: "3552205",
      },
    });
  });

  it("shows a ready profile in homologation and saves only what changed", async () => {
    const success = vi.spyOn(notify, "success");
    const { record } = serveProfile(aFiscalProfile());
    ownerPage();

    expect(
      await screen.findByRole("region", { name: "Situação: Pronto para emitir notas de teste" }),
    ).toBeInTheDocument();
    expect(screen.getByText("BOA SAFRA LTDA:11222333000181")).toBeInTheDocument();
    expect(screen.getByText("30/06/2099")).toBeInTheDocument();
    expect(screen.getByText("Válido")).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "Ambiente das notas" })).getByText("Homologação")).toBeInTheDocument();
    const save = screen.getByRole("button", { name: "Salvar" });
    expect(save).toHaveAttribute("aria-disabled", "true");

    const tradeName = screen.getByRole("textbox", { name: "Nome fantasia (opcional)" });
    await userEvent.clear(tradeName);
    save.focus();
    await userEvent.keyboard("{Enter}");

    await waitFor(() => expect(success).toHaveBeenCalledWith("Alterações salvas."));
    expect(lastBody(record)).toEqual({ trade_name: null });
    expect(screen.getByRole("button", { name: "Salvar" })).toHaveFocus();
  });

  it("says that the payment means is missing and saves the one chosen", async () => {
    const { record } = serveProfile(aFiscalProfile({ payment_means: null }));
    ownerPage();

    expect(await screen.findByRole("region", { name: "Situação: Falta o meio de pagamento na nota" })).toHaveTextContent(
      "Sem ele, nenhuma nota é emitida. Escolha em Dados do emitente, no campo Meio de pagamento na nota.",
    );
    const field = screen.getByRole("combobox", { name: "Meio de pagamento na nota" });
    expect(field).toHaveTextContent("Escolha o meio de pagamento");
    await userEvent.click(field);
    await userEvent.click(await screen.findByRole("option", { name: "Boleto" }));
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    await waitFor(() => expect(lastBody(record)).toEqual({ payment_means: "15" }));
  });

  it("shows the next number as plain text after the first note of each environment", async () => {
    serveProfile(aFiscalProfile({ next_number_locked: true }));
    ownerPage();

    const homologation = await screen.findByRole("group", { name: "Homologação" });
    expect(homologation).toHaveTextContent("Próximo número: 13");
    expect(within(homologation).queryByRole("textbox")).toBeNull();
    const production = screen.getByRole("group", { name: "Produção" });
    expect(within(production).getByRole("textbox", { name: "Número da última nota emitida nesta série" })).toHaveValue("");
  });

  it("shows next_number_locked under the field of the environment that changed and locks it", async () => {
    const { set } = serveProfile(aFiscalProfile());
    server.use(
      http.patch("/fiscal-profile", ({ response }) => {
        set(aFiscalProfile({ next_number: 15, next_number_locked: true }));
        return response(422).json(
          errorBody("next_number_locked", "O próximo número é controlado pelo sistema depois da primeira nota emitida."),
        );
      }),
    );
    ownerPage();

    const homologation = await screen.findByRole("group", { name: "Homologação" });
    const field = within(homologation).getByRole("textbox", { name: "Número da última nota emitida nesta série" });
    await userEvent.clear(field);
    await userEvent.type(field, "40");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(
      await within(homologation).findByText(
        "O próximo número é controlado pelo sistema depois da primeira nota emitida.",
      ),
    ).toBeInTheDocument();
    expect(await within(homologation).findByText("Próximo número: 15")).toBeInTheDocument();
    expect(within(homologation).queryByRole("textbox")).toBeNull();
    const production = screen.getByRole("group", { name: "Produção" });
    expect(within(production).queryByText(/controlado pelo sistema/)).toBeNull();
  });

  it("puts a 422 invalid of the address under its field", async () => {
    serveProfile(aFiscalProfile());
    server.use(
      http.patch("/fiscal-profile", ({ response }) =>
        response(422).json(errorBody("invalid", "Código IBGE inválido. Use 7 números.", "address.city_code")),
      ),
    );
    ownerPage();

    await userEvent.type(await screen.findByRole("textbox", { name: "Rua" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    expect(await screen.findByText("Código IBGE inválido. Use 7 números.")).toBeInTheDocument();
    await waitFor(() =>
      expect(screen.getByRole("combobox", { name: "Município" })).toHaveFocus(),
    );
  });

  it("shows a conflict with the button that reads the profile again", async () => {
    serveProfile(aFiscalProfile());
    server.use(
      http.patch("/fiscal-profile", ({ response }) =>
        response(409).json(errorBody("conflict", "O registro mudou. Atualize e tente de novo.")),
      ),
    );
    ownerPage();

    await userEvent.type(await screen.findByRole("textbox", { name: "Rua" }), " 2");
    await userEvent.click(screen.getByRole("button", { name: "Salvar" }));

    const alert = await screen.findByRole("alert");
    expect(alert).toHaveTextContent("O registro mudou. Atualize e tente de novo.");
    await userEvent.click(within(alert).getByRole("button", { name: "Atualizar" }));
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Rua" })).toHaveValue("Rua das Flores"));
  });

  it("names the producer and the CPF for a company with a CPF", async () => {
    serveProfile(null);
    renderPage(<ProfilePage />, { company: aCompany({ document: "52998224725", kind: "farm" }) });

    expect(await screen.findByRole("textbox", { name: "Nome do produtor" })).toBeInTheDocument();
    expect(screen.getByText("CPF do emitente")).toBeInTheDocument();
    expect(screen.getByText("529.982.247-25")).toBeInTheDocument();
  });

  it("asks for the certificate when the profile has none and blocks production with a reason", async () => {
    serveProfile(aFiscalProfile({ certificate: null }));
    ownerPage();

    const status = await screen.findByRole("region", { name: "Situação: Falta o certificado digital" });
    expect(within(status).getByRole("button", { name: "Enviar certificado" })).toBeInTheDocument();
    expect(screen.getByText("Nenhum certificado enviado.")).toBeInTheDocument();
    const production = screen.getByRole("button", { name: "Passar para produção" });
    expect(production).toBeDisabled();
    expect(production).toHaveAccessibleDescription("Envie o certificado digital para passar para produção.");
  });

  it("says when the certificate expired", async () => {
    serveProfile(aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2026-10-10T12:00:00Z" } }));
    ownerPage();

    const status = await screen.findByRole("region", { name: "Situação: O certificado digital venceu" });
    expect(status).toHaveTextContent("Venceu em 10/10/2026. Envie um novo para voltar a emitir notas.");
    expect(within(status).getByRole("button", { name: "Enviar novo certificado" })).toBeInTheDocument();
    expect(screen.getByText("Vencido")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Passar para produção" })).toHaveAccessibleDescription(
      "O certificado venceu. Envie um novo para passar para produção.",
    );
  });

  it("shows the expiry badge in the last 30 days", async () => {
    serveProfile(aFiscalProfile({ certificate: { owner: "BOA SAFRA", expires_at: "2026-10-28T12:00:00Z" } }));
    ownerPage();

    expect(await screen.findByText("Vence em 12 dias")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Situação: Pronto para emitir notas de teste" })).toBeInTheDocument();
  });

  it("moves to production after the typed confirmation", async () => {
    const success = vi.spyOn(notify, "success");
    const { set } = serveProfile(aFiscalProfile({ next_production_number: 1235 }));
    let sent: unknown = null;
    server.use(
      http.post("/fiscal-profile/environment", async ({ request, response }) => {
        sent = await request.json();
        set(aFiscalProfile({ environment: "production" }));
        return response(200).json({ data: aFiscalProfile({ environment: "production" }) });
      }),
    );
    ownerPage();

    await userEvent.click(await screen.findByRole("button", { name: "Passar para produção" }));
    const dialog = await screen.findByRole("alertdialog", { name: "Passar a emitir notas com valor fiscal?" });
    expect(dialog).toHaveTextContent("A próxima nota em produção será a nº 1.235.");
    const confirm = within(dialog).getByRole("button", { name: "Passar para produção" });
    expect(confirm).toBeDisabled();
    await userEvent.type(within(dialog).getByRole("textbox", { name: "Para confirmar, digite PRODUÇÃO" }), " producao ");
    expect(confirm).toBeEnabled();
    await userEvent.click(confirm);

    await waitFor(() => expect(success).toHaveBeenCalledWith("Ambiente alterado para produção."));
    expect(sent).toEqual({ environment: "production" });
    expect(await screen.findByRole("region", { name: "Situação: Emissão em produção ainda não liberada" })).toBeInTheDocument();
    expect(screen.getByText("Ambiente: Produção.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Passar para produção" })).toBeNull();
  });

  it("keeps the confirmation open with fiscal_profile_incomplete", async () => {
    serveProfile(aFiscalProfile({ next_production_number: 1 }));
    server.use(
      http.post("/fiscal-profile/environment", ({ response }) =>
        response(422).json(
          errorBody(
            "fiscal_profile_incomplete",
            "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.",
          ),
        ),
      ),
    );
    ownerPage();

    await userEvent.click(await screen.findByRole("button", { name: "Passar para produção" }));
    const dialog = await screen.findByRole("alertdialog");
    await userEvent.type(within(dialog).getByRole("textbox"), "PRODUÇÃO");
    await userEvent.click(within(dialog).getByRole("button", { name: "Passar para produção" }));

    expect(await within(dialog).findByRole("alert")).toHaveTextContent(
      "Para emitir notas, complete o perfil fiscal e envie um certificado digital válido.",
    );
  });
});

describe("CertificateDialog on the profile", () => {
  const pfx = () => new File(["certificado"], "certificado-boasafra.pfx", { type: "application/x-pkcs12" });

  function serveCertificate(reply: (form: FormData) => Response | Promise<Response>) {
    const forms: FormData[] = [];
    server.use(
      http.post("/fiscal-profile/certificate", async ({ request }) => {
        const form = await request.formData();
        forms.push(form);
        return reply(form);
      }),
    );
    return forms;
  }

  it("sends the file and the password as multipart and updates the section", async () => {
    const success = vi.spyOn(notify, "success");
    const { set } = serveProfile(aFiscalProfile({ certificate: null }));
    const renewed = aFiscalProfile({ certificate: { owner: "NOVO TITULAR", expires_at: "2099-10-01T12:00:00Z" } });
    const forms = serveCertificate(() => {
      set(renewed);
      return Response.json({ data: renewed });
    });
    ownerPage();

    await userEvent.click(within(await screen.findByRole("region", { name: /Falta o certificado/ })).getByRole("button"));
    const dialog = await screen.findByRole("dialog", { name: "Enviar certificado digital" });
    expect(dialog).toHaveTextContent(
      "O certificado precisa ser da mesma empresa: os 8 primeiros números do CNPJ têm de ser iguais. O arquivo e a senha ficam guardados com criptografia.",
    );
    const fileInput = within(dialog).getByLabelText("Arquivo do certificado");
    expect(fileInput).toHaveFocus();
    await userEvent.upload(fileInput, pfx());
    const password = within(dialog).getByLabelText("Senha do certificado");
    await userEvent.type(password, "segredo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Mostrar senha" }));
    expect(password).toHaveAttribute("type", "text");
    expect(within(dialog).getByRole("button", { name: "Ocultar senha" })).toHaveAttribute("aria-pressed", "true");
    await userEvent.click(within(dialog).getByRole("button", { name: "Enviar certificado" }));

    await waitFor(() => expect(success).toHaveBeenCalledWith("Certificado enviado."));
    expect(forms).toHaveLength(1);
    expect([...forms[0].keys()].sort()).toEqual(["file", "password"]);
    expect(forms[0].get("password")).toBe("segredo");
    const sentFile = forms[0].get("file");
    expect(sentFile instanceof Blob ? await sentFile.text() : null).toBe("certificado");
    expect(await screen.findByText("NOVO TITULAR")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("refuses a file with another ending and one over 64 KB before sending", async () => {
    serveProfile(aFiscalProfile());
    ownerPage();

    await userEvent.click(await screen.findByRole("button", { name: "Trocar certificado" }));
    const dialog = await screen.findByRole("dialog", { name: "Trocar certificado digital" });
    expect(dialog).toHaveTextContent("O certificado atual deixa de valer e é trocado por este.");
    const fileInput = within(dialog).getByLabelText("Arquivo do certificado");
    await userEvent.upload(fileInput, new File(["x"], "certificado.txt"), { applyAccept: false });
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));
    expect(await within(dialog).findByText("Use o arquivo do certificado, com final .pfx ou .p12.")).toBeInTheDocument();

    await userEvent.upload(fileInput, new File([new Uint8Array(65_537)], "grande.p12"));
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));
    expect(
      await within(dialog).findByText("O arquivo passa de 64 KB: não parece um certificado A1 (.pfx)."),
    ).toBeInTheDocument();
    expect(within(dialog).getByText("Informe a senha do certificado.")).toBeInTheDocument();
  });

  it("shows the busy refusal under the file and clears the password", async () => {
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(
        errorBody(
          "invalid",
          "O sistema está ocupado agora. Tente enviar o certificado de novo em alguns instantes.",
          "file",
        ),
        { status: 422 },
      ),
    );
    ownerPage();

    await userEvent.click(await screen.findByRole("button", { name: "Trocar certificado" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.upload(within(dialog).getByLabelText("Arquivo do certificado"), pfx());
    await userEvent.type(within(dialog).getByLabelText("Senha do certificado"), "segredo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));

    expect(
      await within(dialog).findByText(
        "O sistema está ocupado agora. Tente enviar o certificado de novo em alguns instantes.",
      ),
    ).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Senha do certificado")).toHaveValue("");
    expect(within(dialog).getByText("certificado-boasafra.pfx")).toBeInTheDocument();
    await waitFor(() => expect(within(dialog).getByLabelText("Arquivo do certificado")).toHaveFocus());
  });

  it("puts a wrong password under the password, cleared and focused", async () => {
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(
        errorBody("invalid", "Não foi possível abrir o certificado. Confira o arquivo (.pfx) e a senha.", "password"),
        { status: 422 },
      ),
    );
    ownerPage();

    await userEvent.click(await screen.findByRole("button", { name: "Trocar certificado" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.upload(within(dialog).getByLabelText("Arquivo do certificado"), pfx());
    await userEvent.type(within(dialog).getByLabelText("Senha do certificado"), "errada");
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));

    expect(
      await within(dialog).findByText("Não foi possível abrir o certificado. Confira o arquivo (.pfx) e a senha."),
    ).toBeInTheDocument();
    const password = within(dialog).getByLabelText("Senha do certificado");
    expect(password).toHaveValue("");
    await waitFor(() => expect(password).toHaveFocus());
  });

  it("shows a toast for the rate limit and keeps the dialog", async () => {
    const error = vi.spyOn(notify, "error");
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(errorBody("too_many_requests", "Muitas tentativas. Aguarde um minuto."), { status: 429 }),
    );
    ownerPage();

    await userEvent.click(await screen.findByRole("button", { name: "Trocar certificado" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.upload(within(dialog).getByLabelText("Arquivo do certificado"), pfx());
    await userEvent.type(within(dialog).getByLabelText("Senha do certificado"), "segredo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));

    await waitFor(() => expect(error).toHaveBeenCalledWith("Muitas tentativas. Aguarde um minuto."));
    expect(screen.getByRole("dialog")).toBeInTheDocument();
  });

  it("shows a conflict in the dialog with Tentar de novo", async () => {
    serveProfile(aFiscalProfile());
    serveCertificate(() =>
      Response.json(errorBody("conflict", "O perfil mudou ao mesmo tempo."), { status: 409 }),
    );
    ownerPage();

    await userEvent.click(await screen.findByRole("button", { name: "Trocar certificado" }));
    const dialog = await screen.findByRole("dialog");
    await userEvent.upload(within(dialog).getByLabelText("Arquivo do certificado"), pfx());
    await userEvent.type(within(dialog).getByLabelText("Senha do certificado"), "segredo");
    await userEvent.click(within(dialog).getByRole("button", { name: "Trocar certificado" }));

    const alert = await within(dialog).findByRole("alert");
    expect(alert).toHaveTextContent("O perfil mudou ao mesmo tempo.");
    expect(within(alert).getByRole("button", { name: "Tentar de novo" })).toBeInTheDocument();
    expect(within(dialog).getByLabelText("Senha do certificado")).toHaveValue("");
  });

  it("opens at once from the banner's link", async () => {
    serveProfile(aFiscalProfile());
    ownerPage("?certificado=enviar");

    expect(await screen.findByRole("dialog", { name: "Trocar certificado digital" })).toBeInTheDocument();
  });

  it("is never offered before the first save, even from the link", async () => {
    serveProfile(null);
    ownerPage("?certificado=enviar");

    await screen.findByRole("region", { name: "Situação: Perfil fiscal ainda não preenchido" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("names the CPF for a company with a CPF", async () => {
    serveProfile(aFiscalProfile({ document: "52998224725", document_kind: "cpf" }));
    ownerPage();

    await userEvent.click(await screen.findByRole("button", { name: "Trocar certificado" }));
    expect(await screen.findByRole("dialog")).toHaveTextContent(
      "O certificado precisa ser do mesmo CPF da companhia.",
    );
  });
});
