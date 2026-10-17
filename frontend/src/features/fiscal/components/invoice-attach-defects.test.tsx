import { configure, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { draftKey } from "@/lib/drafts";
import { aUser } from "@/test/factories";
import { resetNavigation } from "@/test/navigation";

import { activeCompany, meQueryClient, renderPage } from "../test/helpers";
import { InvoiceAttachPage } from "./invoice-attach-form";

vi.hoisted(async () => {
  const { installNodeMultipart } = await import("@/test/node-multipart");
  await installNodeMultipart();
});

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

vi.setConfig({ testTimeout: 90_000 });
configure({ asyncUtilTimeout: 8_000 });

const VALID_KEY = "35261011222333000181550010000000121000000120";
const ISSUER_CNPJ_IN_THE_KEY = "11222333000181";
const KEY = draftKey(aUser().id, activeCompany.id, "nota-recebida");

const stepHeading = (name: string) => screen.findByRole("heading", { level: 2, name });

beforeEach(() => resetNavigation());

describe("InvoiceAttachPage, what the draft never holds", () => {
  it("keeps the access key out of the draft, since its positions 7 to 20 are the issuer's CNPJ", async () => {
    const { unmount } = renderPage(<InvoiceAttachPage />, { queryClient: meQueryClient() });
    await userEvent.upload(await screen.findByLabelText("PDF da nota (opcional)"), new File(["%PDF"], "nf.pdf"));
    await userEvent.click(screen.getByRole("button", { name: "Continuar" }));
    await stepHeading("A nota");
    await userEvent.type(screen.getByRole("textbox", { name: "Chave de acesso" }), VALID_KEY);
    await userEvent.type(screen.getByRole("textbox", { name: "Número" }), "4821");

    window.dispatchEvent(new Event("pagehide"));

    const raw = window.sessionStorage.getItem(KEY) ?? "";
    expect(raw).not.toBe("");
    expect(raw).not.toContain(VALID_KEY);
    expect(raw).not.toContain(ISSUER_CNPJ_IN_THE_KEY);
    expect(JSON.parse(raw).values).not.toHaveProperty("access_key");
    expect(JSON.parse(raw).omitted).toContain("access_key");
    unmount();

    renderPage(<InvoiceAttachPage />, { queryClient: meQueryClient() });
    await stepHeading("A nota");
    expect(screen.getByText(/Por segurança, não guardamos: Chave de acesso/)).toBeInTheDocument();
    expect(screen.getByRole("textbox", { name: "Chave de acesso" })).toHaveValue("");
    expect(screen.getByRole("textbox", { name: "Número" })).toHaveValue("4821");
  });
});
