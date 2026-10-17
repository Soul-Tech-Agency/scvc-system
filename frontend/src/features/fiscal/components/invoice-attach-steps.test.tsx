import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { draftKey } from "@/lib/drafts";
import { aUser } from "@/test/factories";
import { http } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { resetNavigation } from "@/test/navigation";

import { aPurchase } from "../test/factories";
import { activeCompany, meQueryClient, renderPage } from "../test/helpers";
import { InvoiceAttachPage } from "./invoice-attach-form";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 60_000 });
configure({ asyncUtilTimeout: 5_000 });

const VALID_KEY = "35261011222333000181550010000000121000000120";
const ISSUER_CNPJ = "11444777000161";
const RECIPIENT_CPF = "52998224725";
const KEY = draftKey(aUser().id, activeCompany.id, "nota-recebida");
const purchase = aPurchase();

const stepHeading = (name: string) => screen.findByRole("heading", { level: 2, name });

async function continueTo(name: string) {
  await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
  await stepHeading(name);
}

async function typeUpToTheIssuer() {
  await userEvent.upload(await screen.findByLabelText("PDF da nota (opcional)"), new File(["%PDF"], "nf-4821.pdf"));
  await continueTo("A nota");
  await userEvent.type(screen.getByRole("textbox", { name: "Chave de acesso" }), VALID_KEY);
  await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");
  await continueTo("Emitente e valor");
  await userEvent.type(screen.getByRole("textbox", { name: "Nome de quem emitiu" }), "Agro Insumos Ltda");
  await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ de quem emitiu" }), ISSUER_CNPJ);
  await userEvent.type(screen.getByRole("textbox", { name: "CPF ou CNPJ do destinatário (opcional)" }), RECIPIENT_CPF);
  await userEvent.type(screen.getByRole("textbox", { name: "Valor total" }), "2196000");
}

beforeEach(() => resetNavigation());

describe("InvoiceAttachPage steps and draft", () => {
  it("marks the link step as optional and says it can be left empty", async () => {
    renderPage(<InvoiceAttachPage />);

    await userEvent.upload(await screen.findByLabelText("XML da nota (opcional)"), new File(["<nfe/>"], "nf.xml"));
    await continueTo("A que se refere (opcional)");

    expect(screen.getByText("Estes dados são opcionais. Continue se não tiver agora.")).toBeInTheDocument();
    expect(screen.getByText("Etapa 2 de 2")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Anexar nota" })).toHaveAttribute("type", "submit");
  });

  it("keeps the typed note in the draft, but never the files, the access key, nor the documents", async () => {
    const { unmount } = renderPage(<InvoiceAttachPage />, { queryClient: meQueryClient() });
    await typeUpToTheIssuer();

    window.dispatchEvent(new Event("pagehide"));

    const raw = window.sessionStorage.getItem(KEY) ?? "";
    expect(raw).not.toBe("");
    for (const secret of [
      VALID_KEY,
      "11222333000181",
      ISSUER_CNPJ,
      RECIPIENT_CPF,
      "11.444.777/0001-61",
      "529.982.247-25",
      "nf-4821.pdf",
      "%PDF",
    ]) {
      expect(raw).not.toContain(secret);
    }
    const stored = JSON.parse(raw);
    expect(stored.step).toBe("emitente");
    expect(stored.omitted).toEqual(
      expect.arrayContaining(["pdf", "access_key", "issuer_document", "recipient_document"]),
    );
    expect(stored.values).toMatchObject({ number: "4821", issuer_name: "Agro Insumos Ltda" });
    expect(stored.values).not.toHaveProperty("pdf");
    expect(stored.values).not.toHaveProperty("access_key");
    expect(stored.values).not.toHaveProperty("issuer_document");
    expect(stored.values).not.toHaveProperty("recipient_document");
    unmount();

    renderPage(<InvoiceAttachPage />, { queryClient: meQueryClient() });

    await stepHeading("Emitente e valor");
    expect(screen.getByText("Recuperamos o que você digitou.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Por segurança, não guardamos: Chave de acesso, CPF ou CNPJ de quem emitiu, CPF ou CNPJ do destinatário. Preencha de novo.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByText("Por segurança, não guardamos os arquivos. Escolha de novo.")).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Nome de quem emitiu" })).toHaveValue("Agro Insumos Ltda");
    expect(screen.getByRole("textbox", { name: "CPF ou CNPJ de quem emitiu" })).toHaveValue("");
  });

  it("applies no draft when the link brings an operation", async () => {
    window.sessionStorage.setItem(
      KEY,
      JSON.stringify({
        version: 1,
        savedAt: new Date().toISOString(),
        step: "emitente",
        furthest: "emitente",
        values: { number: "999", issuer_name: "Outro emitente" },
        omitted: [],
      }),
    );
    server.use(http.get("/purchases/{id}", ({ response }) => response(200).json({ data: purchase })));
    renderPage(<InvoiceAttachPage operation="purchase" operationId={purchase.id} />, { queryClient: meQueryClient() });

    await stepHeading("Arquivos");
    expect(screen.queryByText("Recuperamos o que você digitou.")).toBeNull();
    expect(screen.getByText("Etapa 1 de 4")).toBeInTheDocument();
  });
});
