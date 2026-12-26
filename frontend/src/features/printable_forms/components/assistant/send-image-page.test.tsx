import { act, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import type { Company } from "@/lib/account/queries";
import { ApiError, networkError } from "@/lib/api/api-error";
import { uploadWithProgress } from "@/lib/api/upload";
import { readImageSize } from "@/lib/image-size";
import { aCompany } from "@/test/factories";
import { server } from "@/test/msw/server";
import { resetNavigation, setLocation } from "@/test/navigation";

import type { Template } from "../../api/types";
import { TEMPLATE_ID, aPublishedTemplate, anImage } from "../../test/factories";
import { errorJson, renderForms, url } from "../../test/helpers";
import { SendImagePage } from "./send-image-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/api/upload", async (original) => ({ ...(await original<typeof import("@/lib/api/upload")>()), uploadWithProgress: vi.fn() }));
vi.mock("@/lib/image-size", () => ({ readImageSize: vi.fn() }));
vi.setConfig({ testTimeout: 30_000 });

const upload = vi.mocked(uploadWithProgress);
const LINKED = "0193a000-0000-7000-8000-0000000000d2";
const FILE = new File(["x"], "Fachada nova.jpg", { type: "image/jpeg" });
const linked = (permissions = ["printable_form_template:manage"]) =>
  aCompany({ id: LINKED, name: "Cerealista Rio Verde", membership: { member_id: "m1", role: "restricted", permissions, effective_permissions: permissions } });

function open({ company = linked(), template = aPublishedTemplate(), id = TEMPLATE_ID, search = `empresa=${LINKED}` }: { company?: Company; template?: Template | Response; id?: string; search?: string } = {}) {
  const asked: (string | null)[] = [];
  setLocation(`/formularios/modelos/${id}/imagens/enviar`, search);
  server.use(
    http.get(url("/companies"), () => HttpResponse.json({ data: [aCompany(), company], meta: { total: 2, page: 1, per_page: 100 } })),
    http.get(url("/printable-forms/templates/:id"), ({ request }) => {
      asked.push(request.headers.get("X-Company-Id"));
      return template instanceof Response ? template : HttpResponse.json({ data: template });
    }),
  );
  renderForms(<SendImagePage id={id} />);
  return asked;
}

beforeEach(() => {
  resetNavigation();
  upload.mockReset();
  vi.mocked(readImageSize).mockReset().mockResolvedValue({ width: 800, height: 450 });
  vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:image");
  vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
});

describe("Enviar imagem para o modelo", () => {
  it("shows where the image goes, sends it in the link's company and gives the message for the conversation", async () => {
    const user = userEvent.setup();
    const asked = open();
    expect(await screen.findByText("Cerealista Rio Verde")).toBeInTheDocument();
    expect(screen.getByText("Contrato de compra de grãos")).toBeInTheDocument();
    expect(asked).toEqual([LINKED]);
    expect(upload).not.toHaveBeenCalled();
    const image = anImage({ name: "Fachada <b>nova</b>" });
    upload.mockResolvedValue({ data: image });
    await user.upload(screen.getByLabelText("Escolher arquivo"), FILE);
    await waitFor(() => expect(screen.getByRole("textbox", { name: "Nome da imagem" })).toHaveValue("Fachada nova"));
    await user.click(screen.getByRole("button", { name: "Enviar imagem" }));
    expect(await screen.findByText("Imagem enviada. Volte à conversa e diga ao Claude onde colocar.")).toHaveFocus();
    expect(upload).toHaveBeenCalledWith("/printable-forms/images", FILE, expect.objectContaining({ companyId: LINKED, parts: [["name", "Fachada nova"], ["purpose", "image"]] }));
    expect(screen.getByText("Fachada <b>nova</b>")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Copiar nome" }));
    expect(await navigator.clipboard.readText()).toBe("Fachada <b>nova</b>");
    await user.click(screen.getByRole("button", { name: "Enviar outra imagem" }));
    expect(screen.getByLabelText("Escolher arquivo")).toBeEnabled();
    expect(screen.getByRole("heading", { level: 1 })).toHaveFocus();
  });

  it("keeps the file and the name after a failure, and says when the company is at its limit", async () => {
    const user = userEvent.setup();
    open();
    await user.upload(await screen.findByLabelText("Escolher arquivo"), FILE);
    upload.mockRejectedValueOnce(networkError());
    await user.click(await screen.findByRole("button", { name: "Enviar imagem" }));
    const again = await screen.findByRole("button", { name: "Tentar de novo" });
    expect(screen.getByRole("textbox", { name: "Nome da imagem" })).toHaveValue("Fachada nova");
    const full = "A companhia já tem o máximo de 200 imagens de modelos. Use uma das já enviadas ou exclua uma que nenhum modelo usa.";
    upload.mockRejectedValueOnce(new ApiError({ status: 422, code: "invalid", message: full, field: "file" }));
    await user.click(again);
    expect(await screen.findByText(full)).toBeInTheDocument();
  });

  it("asks before leaving while the image is being sent", async () => {
    const user = userEvent.setup();
    open();
    await user.upload(await screen.findByLabelText("Escolher arquivo"), FILE);
    let finish = () => {};
    upload.mockImplementation(() => new Promise((resolve) => (finish = () => resolve({ data: anImage() }))));
    await user.click(await screen.findByRole("button", { name: "Enviar imagem" }));
    const away = document.createElement("a");
    away.href = "/painel";
    document.body.append(away);
    act(() => away.click());
    expect(await screen.findByRole("alertdialog", { name: "Sair sem terminar o envio?" })).toHaveAccessibleDescription("O envio da imagem será cancelado.");
    away.remove();
    await user.click(screen.getByRole("button", { name: "Voltar" }));
    act(() => finish());
    expect(await screen.findByText(/^Imagem enviada\./)).toBeInTheDocument();
  });

  it.each([
    ["no company", { search: "" }],
    ["a malformed company", { search: "empresa=abc" }],
    ["a malformed template", { id: "abc" }],
  ])("says Link incompleto with %s, without asking the server", async (_case, options) => {
    const asked = open(options);
    expect(await screen.findByRole("heading", { name: "Link incompleto" })).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Ir para o sistema" })).toHaveAttribute("href", "/");
    expect(asked).toEqual([]);
  });

  it("asks nothing of a company the person isn't in", async () => {
    const asked = open({ search: "empresa=0193a000-0000-7000-8000-0000000000d9" });
    expect(await screen.findByRole("heading", { name: "Modelo não encontrado." })).toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("says Modelo não encontrado for a template the company doesn't have", async () => {
    open({ template: HttpResponse.json(errorJson("not_found", "Não encontrado."), { status: 404 }) });
    expect(await screen.findByRole("heading", { name: "Modelo não encontrado." })).toBeInTheDocument();
  });

  it("asks for the permission in the link's company, not in the active one", async () => {
    const asked = open({ company: linked(["printable_form:read"]) });
    expect(await screen.findByText("Você não pode enviar imagens para modelos desta companhia.")).toBeInTheDocument();
    expect(asked).toEqual([]);
  });

  it("offers no file for an archived template", async () => {
    open({ template: aPublishedTemplate({ archived: true }) });
    expect(await screen.findByRole("heading", { name: "Este modelo está arquivado. Reative-o para editar." })).toBeInTheDocument();
    expect(screen.queryByLabelText("Escolher arquivo")).not.toBeInTheDocument();
  });
});
