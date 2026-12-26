import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { ActiveCompanyProvider } from "@/lib/account/active-company-context";
import { companyKeys } from "@/lib/account/keys";
import type { Company } from "@/lib/account/queries";
import { ApiError, networkError } from "@/lib/api/api-error";
import { uploadWithProgress, type UploadOptions } from "@/lib/api/upload";
import { readImageSize } from "@/lib/image-size";
import { notify } from "@/lib/notify";
import { aCompany, errorBody, pageOf } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";
import { renderWithProviders } from "@/test/render";

import type { CompanyLogo } from "../api/company-logo";
import { LOGO_TEXTS } from "./company-logo-section";
import { CompanySettings } from "./company-settings";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/api/upload", async (original) => ({
  ...(await original<typeof import("@/lib/api/upload")>()),
  uploadWithProgress: vi.fn(),
}));
vi.mock("@/lib/image-size", () => ({ readImageSize: vi.fn() }));

const upload = vi.mocked(uploadWithProgress);
const readSize = vi.mocked(readImageSize);

const OLD: CompanyLogo = { media_type: "image/png", width_px: 480, height_px: 160, updated_at: "2026-11-26T12:00:00Z" };
const NEW: CompanyLogo = { media_type: "image/jpeg", width_px: 600, height_px: 200, updated_at: "2026-12-26T12:00:00Z" };
const PNG = new File(["logo"], "logo-nova.png", { type: "image/png" });

const editing = { member_id: "m3", role: "restricted" as const, permissions: ["company:update"], effective_permissions: ["company:update"] };
const reading = { member_id: "m2", role: "restricted" as const, permissions: [], effective_permissions: [] };

function renderPage({ logo = null, membership }: { logo?: CompanyLogo | null; membership?: Company["membership"] } = {}) {
  const state = { company: aCompany({ logo, ...(membership ? { membership } : {}) }), images: 0 };
  server.use(
    http.get("/company", ({ response }) => response(200).json({ data: state.company })),
    http.get("/company-links", ({ response }) => response(200).json(pageOf([]))),
    http.get("/company/logo", ({ response }) => {
      state.images += 1;
      return response.untyped(new HttpResponse("logo", { headers: { "Content-Type": "image/png" } }));
    }),
  );
  const { company } = state;
  const rendered = renderWithProviders(
    <ActiveCompanyProvider
      value={{ company, membership: company.membership ?? { member_id: null, role: "restricted", permissions: [] } }}
    >
      <CompanySettings />
    </ActiveCompanyProvider>,
  );
  const cached = () => rendered.queryClient.getQueryData<Company>(companyKeys.detail(company.id));
  return { state, cached };
}

const picker = (name: string = LOGO_TEXTS.send) => screen.findByLabelText<HTMLInputElement>(name);
const save = () => screen.findByRole("button", { name: LOGO_TEXTS.save });

const announced = () => screen.getAllByRole("status").map((status) => status.textContent);

async function chooseAndSave(name?: string) {
  await userEvent.upload(await picker(name), PNG);
  await userEvent.click(await save());
}

describe("CompanyLogoSection", () => {
  beforeEach(() => {
    resetNavigation();
    window.location.hash = "";
    upload.mockReset();
    readSize.mockReset().mockResolvedValue({ width: 600, height: 200 });
    vi.spyOn(notify, "success").mockImplementation(() => 1);
    vi.spyOn(notify, "error").mockImplementation(() => 1);
    vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:logo");
    vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
  });

  it("says the limits, and that documents do not use it yet, before anything is chosen", async () => {
    renderPage();

    expect(await screen.findByRole("heading", { level: 2, name: LOGO_TEXTS.title })).toBeInTheDocument();
    expect(screen.getByText(LOGO_TEXTS.none)).toBeInTheDocument();
    expect(screen.getByText(LOGO_TEXTS.notPrintedYet)).toBeInTheDocument();
    expect(await picker()).toHaveAccessibleDescription(`${LOGO_TEXTS.limits} ${LOGO_TEXTS.hiddenData}`);
    expect(screen.queryByRole("button", { name: LOGO_TEXTS.remove })).not.toBeInTheDocument();
  });

  it("shows the logo to a member who may not change it, without the controls", async () => {
    renderPage({ logo: OLD, membership: reading });

    expect(await screen.findByRole("img", { name: `${LOGO_TEXTS.title}, 480 por 160 pixels` })).toBeInTheDocument();
    expect(screen.getByText("480 × 160 px · atualizado em 26/11/2026")).toBeInTheDocument();
    expect(screen.queryByLabelText(LOGO_TEXTS.replace)).not.toBeInTheDocument();
    expect(screen.queryByRole("button", { name: LOGO_TEXTS.remove })).not.toBeInTheDocument();
    expect(screen.queryByText(LOGO_TEXTS.limits, { exact: false })).not.toBeInTheDocument();
  });

  it("is absent while the server does not know the logo", async () => {
    const { state } = renderPage();
    delete state.company.logo;

    expect(await screen.findByRole("heading", { level: 2, name: "Dados" })).toBeInTheDocument();
    expect(screen.queryByRole("heading", { name: LOGO_TEXTS.title })).not.toBeInTheDocument();
  });

  it("shows the chosen image, sends it only on save, with its progress, and shows the new logo", async () => {
    const { state } = renderPage({ logo: OLD, membership: editing });
    let options: UploadOptions = {};
    let answer: (body: unknown) => void = () => undefined;
    upload.mockImplementation((_path, _file, given = {}) => {
      options = given;
      return new Promise((resolve) => {
        answer = resolve as typeof answer;
      });
    });

    await userEvent.upload(await picker(LOGO_TEXTS.replace), PNG);

    expect(await screen.findByRole("img", { name: `${LOGO_TEXTS.notSaved}, 600 por 200 pixels` })).toBeInTheDocument();
    expect(screen.getByText("Arquivo escolhido: logo-nova.png", { exact: false })).toBeInTheDocument();
    expect(await save()).toHaveFocus();
    expect(upload).not.toHaveBeenCalled();

    await userEvent.click(await save());
    expect(upload.mock.calls[0].slice(0, 2)).toEqual(["/company/logo", PNG]);
    expect(options).toMatchObject({ method: "PUT", companyId: state.company.id });
    await waitFor(() => expect(announced()).toContain(LOGO_TEXTS.sendingNow));
    options.onProgress?.({ loaded: 2, total: 4 });
    expect(await screen.findByRole("button", { name: "Enviando… 50%" })).toBeDisabled();
    expect(screen.getByRole("progressbar", { name: LOGO_TEXTS.progress })).toBeInTheDocument();
    options.onProgress?.({ loaded: 4, total: 4 });
    expect(await screen.findByRole("button", { name: LOGO_TEXTS.saving })).toBeDisabled();
    expect(announced()).toContain(LOGO_TEXTS.saving);

    state.company = { ...state.company, logo: NEW };
    answer({ data: NEW });

    expect(await screen.findByRole("img", { name: `${LOGO_TEXTS.title}, 600 por 200 pixels` })).toBeInTheDocument();
    expect(notify.success).toHaveBeenCalledWith(LOGO_TEXTS.saved);
    expect(state.images).toBe(2);
    expect(await picker(LOGO_TEXTS.replace)).toHaveFocus();
  });

  it("goes back to the saved logo on cancel", async () => {
    renderPage({ logo: OLD });

    await userEvent.upload(await picker(LOGO_TEXTS.replace), PNG);
    await userEvent.click(await screen.findByRole("button", { name: LOGO_TEXTS.cancel }));

    expect(await screen.findByRole("img", { name: `${LOGO_TEXTS.title}, 480 por 160 pixels` })).toBeInTheDocument();
    expect(await picker(LOGO_TEXTS.replace)).toHaveFocus();
    expect(upload).not.toHaveBeenCalled();
  });

  it.each([
    ["a file of another type", new File(["x"], "logo.svg", { type: "image/svg+xml" }), LOGO_TEXTS.type],
    ["an empty file", new File([], "logo.png"), LOGO_TEXTS.empty],
    ["a file above 1 MB", new File([new Uint8Array(1024 * 1024 + 1)], "logo.png"), LOGO_TEXTS.tooLarge],
  ])("refuses %s before sending", async (_name, file, message) => {
    renderPage();

    await userEvent.upload(await picker(), file, { applyAccept: false });

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(await picker()).toBeInvalid();
    expect(await picker()).toHaveAccessibleDescription(expect.stringContaining(message));
    expect(screen.queryByRole("button", { name: LOGO_TEXTS.save })).not.toBeInTheDocument();
  });

  it("refuses an image with too many pixels, and one that cannot be read", async () => {
    renderPage();
    readSize.mockResolvedValueOnce({ width: 4097, height: 10 });
    await userEvent.upload(await picker(), PNG);
    expect(await screen.findByRole("alert")).toHaveTextContent(LOGO_TEXTS.tooManyPixels);

    readSize.mockRejectedValueOnce(new Error("broken"));
    await userEvent.upload(await picker(), PNG);
    await waitFor(() => expect(screen.getByRole("alert")).toHaveTextContent(LOGO_TEXTS.unreadable));
  });

  it("shows the server's refusal of the file under the control and drops the file", async () => {
    const message = "A imagem continua acima de 1 MB depois de reduzida. Envie uma imagem mais simples.";
    upload.mockRejectedValue(new ApiError({ status: 422, code: "invalid", message, field: "file" }));
    renderPage();

    await chooseAndSave();

    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(await picker()).toHaveFocus();
  });

  it.each([
    [429, "too_many_requests", "Muitas tentativas. Tente novamente mais tarde."],
    [503, "busy", "Muitos arquivos sendo enviados agora. Tente novamente em instantes."],
  ])("keeps the chosen file after a %i, to try again", async (status, code, message) => {
    upload.mockRejectedValueOnce(new ApiError({ status, code, message }));
    upload.mockResolvedValueOnce({ data: NEW });
    renderPage();

    await chooseAndSave();
    expect(await screen.findByRole("alert")).toHaveTextContent(message);
    expect(await save()).toHaveFocus();
    await userEvent.click(await save());

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith(LOGO_TEXTS.saved));
  });

  it("drops the file and reads the member's permissions again after a 403", async () => {
    const message = "Você não tem permissão para esta ação.";
    upload.mockRejectedValue(new ApiError({ status: 403, code: "forbidden", message }));
    const { state, cached } = renderPage({ logo: OLD });

    await userEvent.upload(await picker(LOGO_TEXTS.replace), PNG);
    state.company = { ...state.company, name: "Outro nome" };
    await userEvent.click(await save());

    await waitFor(() => expect(notify.error).toHaveBeenCalledWith(message));
    await waitFor(() => expect(cached()?.name).toBe("Outro nome"));
  });

  it("reads the company again after a lost answer and shows the logo that was saved", async () => {
    const { state } = renderPage({ logo: OLD });
    upload.mockImplementation(() => {
      state.company = { ...state.company, logo: NEW };
      return Promise.reject(networkError());
    });

    await chooseAndSave(LOGO_TEXTS.replace);

    expect(await screen.findByText(LOGO_TEXTS.found)).toBeInTheDocument();
    expect(await screen.findByRole("img", { name: `${LOGO_TEXTS.title}, 600 por 200 pixels` })).toBeInTheDocument();
    expect(notify.success).not.toHaveBeenCalled();
  });

  it("keeps the file after a lost answer when nothing was saved", async () => {
    upload.mockRejectedValue(networkError());
    renderPage({ logo: OLD });

    await chooseAndSave(LOGO_TEXTS.replace);

    expect(await screen.findByRole("alert")).toHaveTextContent(networkError().message);
    expect(await save()).toBeEnabled();
  });

  it("shows the logo that was saved on cancel when the company could not be read after a lost answer", async () => {
    const { state } = renderPage({ logo: OLD });
    upload.mockImplementation(() => {
      state.company = { ...state.company, logo: NEW };
      server.use(
        http.get("/company", ({ response }) => response(500).json(errorBody("internal", "Falha.")), { once: true }),
      );
      return Promise.reject(networkError());
    });

    await chooseAndSave(LOGO_TEXTS.replace);
    expect(await screen.findByRole("alert")).toHaveTextContent(networkError().message);
    expect(announced()).not.toContain(LOGO_TEXTS.sendingNow);
    await userEvent.click(await screen.findByRole("button", { name: LOGO_TEXTS.cancel }));

    expect(await screen.findByRole("img", { name: `${LOGO_TEXTS.title}, 600 por 200 pixels` })).toBeInTheDocument();
  });

  it("removes the logo after the confirmation and goes back to the picker", async () => {
    const { state } = renderPage({ logo: OLD });
    server.use(
      http.delete("/company/logo", ({ response }) => {
        state.company = { ...state.company, logo: null };
        return response(204).empty();
      }),
    );

    await userEvent.click(await screen.findByRole("button", { name: LOGO_TEXTS.remove }));
    const dialog = screen.getByRole("alertdialog", { name: LOGO_TEXTS.removeTitle });
    expect(within(dialog).getByRole("button", { name: LOGO_TEXTS.cancel })).toHaveFocus();
    await userEvent.click(within(dialog).getByRole("button", { name: LOGO_TEXTS.remove }));

    expect(await screen.findByText(LOGO_TEXTS.none)).toBeInTheDocument();
    expect(notify.success).toHaveBeenCalledWith(LOGO_TEXTS.removed);
    await waitFor(async () => expect(await picker()).toHaveFocus());
  });

  it("takes a removal whose answer was lost, or a logo already removed, as removed", async () => {
    const { state } = renderPage({ logo: OLD });
    server.use(
      http.delete("/company/logo", ({ response }) => {
        state.company = { ...state.company, logo: null };
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );

    await userEvent.click(await screen.findByRole("button", { name: LOGO_TEXTS.remove }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: LOGO_TEXTS.remove }));

    await waitFor(() => expect(notify.success).toHaveBeenCalledWith(LOGO_TEXTS.removed));
    expect(notify.error).not.toHaveBeenCalled();
  });

  it("offers to try again when the image cannot be shown", async () => {
    renderPage({ logo: OLD });
    server.use(
      http.get(
        "/company/logo",
        ({ response }) => response(502).json(errorBody("gateway_error", "Falha.")),
        { once: true },
      ),
    );

    expect(await screen.findByText(LOGO_TEXTS.notShown)).toBeInTheDocument();
    await userEvent.click(screen.getByRole("button", { name: LOGO_TEXTS.retry }));

    expect(await screen.findByRole("img", { name: /480 por 160/ })).toBeInTheDocument();
  });

  it("shows that there is no logo when it was removed meanwhile", async () => {
    const { state } = renderPage({ logo: OLD });
    server.use(
      http.get("/company/logo", ({ response }) => {
        state.company = { ...state.company, logo: null };
        return response(404).json(errorBody("not_found", "Registro não encontrado."));
      }),
    );

    expect(await screen.findByText(LOGO_TEXTS.none)).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: LOGO_TEXTS.retry })).not.toBeInTheDocument();
  });

  it("keeps the logo when another change of the company is answered without it", async () => {
    const { state, cached } = renderPage({ logo: OLD });
    state.company = { ...state.company, assistant_enabled: true };
    server.use(
      http.get("/assistant-connections", ({ response }) => response(200).json(pageOf([]))),
      http.put("/company/assistant", ({ response }) => {
        const answered = { ...state.company, assistant_enabled: false };
        delete answered.logo;
        return response(200).json({ data: answered });
      }),
    );

    await userEvent.click(await screen.findByRole("button", { name: "Desativar o assistente" }));
    await userEvent.click(within(screen.getByRole("alertdialog")).getByRole("button", { name: "Desativar" }));

    await waitFor(() => expect(cached()?.assistant_enabled).toBe(false));
    expect(cached()?.logo).toEqual(OLD);
  });

  it("takes the focus to its heading from a link to it", async () => {
    window.location.hash = "#logotipo";
    renderPage();

    await waitFor(() => expect(screen.getByRole("heading", { name: LOGO_TEXTS.title })).toHaveFocus());
  });
});
