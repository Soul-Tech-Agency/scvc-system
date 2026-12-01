import { configure, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { notify } from "@/lib/notify";
import { seriousAxeViolations } from "@/test/axe";
import { resetNavigation, router } from "@/test/navigation";

import { aCamera, CAMERA_ID, publishUrlsFor, SECRET } from "../test/factories";
import { errorJson, membershipWith, renderCameras, serveFailure, serveRegister } from "../test/helpers";
import { CameraRegisterPage } from "./camera-register-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 30_000 });
configure({ asyncUtilTimeout: 5_000 });

describe("CameraRegisterPage", () => {
  beforeEach(() => {
    resetNavigation();
  });

  it("validates the fields before sending", async () => {
    const registered = serveRegister(aCamera());
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    expect(await screen.findByText("Informe o nome da câmera.")).toBeInTheDocument();
    expect(registered.count).toBe(0);
    expect(screen.getByRole("textbox", { name: "Nome da câmera" })).toHaveAttribute("maxlength", "100");
    expect(screen.getByText("Onde a câmera está. Ajuda a achar a câmera na lista.")).toBeInTheDocument();
  });

  it("registers, shows the URL once with the checklist, and opens the live page after Concluir", async () => {
    const camera = aCamera();
    const registered = serveRegister(camera);
    const success = vi.spyOn(notify, "success");
    const user = userEvent.setup();
    const writeText = vi.spyOn(navigator.clipboard, "writeText");
    const { queryClient } = renderCameras(<CameraRegisterPage />);
    await user.type(screen.getByRole("textbox", { name: "Nome da câmera" }), "  Portaria ");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));

    const dialog = await screen.findByRole("dialog", { name: "Câmera cadastrada" });
    expect(registered.bodies).toEqual([{ name: "Portaria" }]);
    expect(dialog).toHaveAccessibleDescription(/Esta URL aparece só agora/);
    expect(within(dialog).getByText("Portaria · Entrada da fazenda")).toBeInTheDocument();
    expect(within(dialog).getByLabelText("URL da câmera")).toHaveTextContent(publishUrlsFor().url);
    const copy = within(dialog).getByRole("button", { name: "Copiar URL da câmera" });
    await waitFor(() => expect(copy).toHaveFocus());
    await user.click(copy);
    expect(writeText).toHaveBeenCalledWith(publishUrlsFor().url);
    expect(within(dialog).getByText("URL copiada.")).toBeInTheDocument();

    await user.click(within(dialog).getByRole("button", { name: "A câmera pede “servidor” e “chave” separados?" }));
    expect(within(dialog).getByLabelText("Servidor")).toHaveTextContent("rtmp://media.exemplo.com.br:1935/in");
    expect(within(dialog).getByLabelText("Chave de transmissão")).toHaveTextContent(`${CAMERA_ID}?user=scvc&pass=${SECRET}`);
    await user.click(within(dialog).getByRole("button", { name: "A câmera não aceitou a URL?" }));
    expect(within(dialog).getByLabelText("Outro formato da URL")).toHaveTextContent(publishUrlsFor().path_form_url);
    expect(within(dialog).getByText(/escolha o/)).toHaveTextContent("Rede → RTMP: ative, escolha o fluxo extra e cole a URL acima.");
    expect(within(dialog).getByText("Coloque uma placa visível na área filmada: Ambiente monitorado por câmeras.")).toBeInTheDocument();

    const done = within(dialog).getByRole("button", { name: "Concluir" });
    expect(done).toHaveAttribute("aria-disabled", "true");
    await user.click(done);
    expect(router.push).not.toHaveBeenCalled();
    expect(await seriousAxeViolations(dialog, { modalOpen: true })).toEqual([]);

    const cached = JSON.stringify(queryClient.getQueryCache().getAll().map((query) => query.state.data));
    const mutations = JSON.stringify(queryClient.getMutationCache().getAll().map((mutation) => mutation.state.data));
    expect(cached).not.toContain(SECRET);
    expect(mutations).not.toContain(SECRET);
    expect(queryClient.getMutationCache().getAll().map((mutation) => mutation.options.gcTime)).toEqual([0]);

    await user.click(within(dialog).getByRole("checkbox", { name: "Guardei a URL em um lugar seguro" }));
    await user.click(done);
    expect(success).toHaveBeenCalledWith("Câmera cadastrada.");
    expect(router.push).toHaveBeenCalledWith(`/cameras/${CAMERA_ID}`);
  });

  it("keeps the dialog open on Esc", async () => {
    serveRegister(aCamera());
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    await user.type(screen.getByRole("textbox", { name: "Nome da câmera" }), "Portaria");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    await screen.findByRole("dialog", { name: "Câmera cadastrada" });
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Câmera cadastrada" })).toBeInTheDocument();
  });

  it("puts a duplicate name under the field", async () => {
    serveFailure("post", "/cameras", 409, errorJson("camera_name_in_use", "Já existe uma câmera com este nome nesta companhia."));
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    const name = screen.getByRole("textbox", { name: "Nome da câmera" });
    await user.type(name, "Portaria");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    expect(await screen.findByText("Já existe uma câmera com este nome nesta companhia.")).toBeInTheDocument();
    await waitFor(() => expect(name).toHaveFocus());
  });

  it("puts a 422 on its field", async () => {
    serveFailure("post", "/cameras", 422, errorJson("invalid", "O local pode ter até 100 caracteres.", "location"));
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    await user.type(screen.getByRole("textbox", { name: "Nome da câmera" }), "Portaria");
    await user.type(screen.getByRole("textbox", { name: /Local/ }), "Silo");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    expect(await screen.findByText("O local pode ter até 100 caracteres.")).toBeInTheDocument();
  });

  it("shows the not-configured state on a 404", async () => {
    serveFailure("post", "/cameras", 404, errorJson("not_found", "Registro não encontrado."));
    const user = userEvent.setup();
    renderCameras(<CameraRegisterPage />);
    await user.type(screen.getByRole("textbox", { name: "Nome da câmera" }), "Portaria");
    await user.click(screen.getByRole("button", { name: "Cadastrar câmera" }));
    expect(await screen.findByRole("heading", { name: "As câmeras ainda não estão ligadas" })).toBeInTheDocument();
  });

  it("shows ForbiddenState without camera:create", () => {
    renderCameras(<CameraRegisterPage />, { membership: membershipWith(["camera:read"], ["camera:read"]) });
    expect(screen.getByRole("heading", { name: /permissão/i })).toBeInTheDocument();
  });
});
