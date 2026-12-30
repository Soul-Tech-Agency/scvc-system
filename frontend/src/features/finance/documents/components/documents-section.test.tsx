import { screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";

import { renderPage } from "@/features/finance/test/helpers";
import { setViewportWidth } from "@/test/match-media";
import { restrictedTo } from "@/test/render";
import { failTheReread } from "@/test/reread";

import { SETTLEMENT, aDocument, aProof, aSettlementBlock, documentsOf, serveDocuments, TITLE } from "@/test/finance-documents/factories";
import { DocumentsSection } from "./documents-section";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);

const title = {
  id: TITLE,
  description: "Energia de setembro",
  kind: "payable",
  settlements: [{ id: "s1", settled_on: "2026-11-13", receipt_missing: false }],
  indicators: { missing_receipt: false, missing_invoice: false, receipt_mismatch: false },
};

describe("DocumentsSection", () => {
  it("groups by type, shows the original and the standardized name, and the estornada label", async () => {
    serveDocuments(() =>
      documentsOf({
        settlements: [aSettlementBlock({ reversed: true, documents: [aProof({ warnings: { divergence: { amount: 1_098_000, linked_net_total: 1_120_000, settlements: [{ id: "s", net: 1_120_000 }] }, duplicates: [] } })] })],
      }),
    );
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByRole("heading", { level: 2, name: "Documentos (2)" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Nota fiscal" })).toBeInTheDocument();
    expect(screen.getByRole("heading", { level: 3, name: "Comprovante de pagamento" })).toBeInTheDocument();
    expect(screen.getByText("NFe_35261012.xml")).toBeInTheDocument();
    expect(screen.getByText("Nome ao baixar: nota-fiscal-4821-1.xml")).toBeInTheDocument();
    expect(screen.getByText("Baixa estornada")).toBeInTheDocument();
    expect(screen.getByText("A baixa foi estornada. O comprovante continua guardado.")).toBeInTheDocument();
    expect(screen.queryByText("Divergência de valor")).not.toBeInTheDocument();
  });

  it("shows the divergence of an active baixa in words", async () => {
    serveDocuments(() =>
      documentsOf({ settlements: [aSettlementBlock({ documents: [aProof({ warnings: { divergence: { amount: 1_098_000, linked_net_total: 1_120_000, settlements: [{ id: "s", net: 1_120_000 }] }, duplicates: [] } })] })] }),
    );
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByText("Divergência de valor")).toBeInTheDocument();
    expect(screen.getByText(/O comprovante diz R\$\s10\.980,00; a baixa pagou R\$\s11\.200,00/)).toBeInTheDocument();
  });

  it("shows an access key with letters in full", async () => {
    const key = "35261012ABC345000155001000004821112345678008";
    serveDocuments(() => documentsOf({ own: [aDocument({ fields: { access_key: key, number: "4821" } })], settlements: [] }));
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByText("3526 1012 ABC3 4500 0155 0010 0000 4821 1123 4567 8008")).toBeInTheDocument();
  });

  it("does not claim another source for the nota before the documents load", async () => {
    serveDocuments(() => documentsOf({ own: [], settlements: [] }));
    renderPage(<DocumentsSection title={title} />);
    expect(screen.queryByText(/Nota fiscal: registrada/)).not.toBeInTheDocument();
    expect(await screen.findByText(/Nota fiscal: registrada/)).toBeInTheDocument();
  });

  it("marks an XML kept without a verified signature", async () => {
    serveDocuments(() => documentsOf({ own: [aDocument({ signature: "absent" })], settlements: [] }));
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByText("Assinatura não verificada")).toBeInTheDocument();
  });

  it("links a compensated baixa to the contract", async () => {
    serveDocuments(() =>
      documentsOf({
        own: [],
        settlements: [aSettlementBlock({ kind: "offset", documents: [], offset: { id: "o1", contract_id: "c1", contract_number: "012/2026", sale_id: "sale1", fiscal_notes: [{ invoice_id: "inv1", access_key: null }] } })],
      }),
    );
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByText("Compensado na troca")).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Contrato 012/2026" })).toHaveAttribute("href", "/comercial/contratos/c1");
    expect(screen.getByRole("link", { name: "Ver nota fiscal" })).toHaveAttribute("href", "/fiscal/notas/inv1");
  });

  it("offers no attach or change controls to a member who cannot attach", async () => {
    serveDocuments(() => documentsOf());
    renderPage(<DocumentsSection title={title} />, { membership: restrictedTo("title:read", "settlement:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Documentos (2)" })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Anexar documento" })).not.toBeInTheDocument();
    await userEvent.click(screen.getAllByRole("button", { name: /^Ações do documento/ })[0]);
    expect(screen.queryByRole("menuitem", { name: "Editar campos" })).not.toBeInTheDocument();
    expect(screen.queryByRole("menuitem", { name: /Desvincular/ })).not.toBeInTheDocument();
  });

  it("lets a title:update-only member attach but not change or unlink account documents", async () => {
    serveDocuments(() => documentsOf());
    renderPage(<DocumentsSection title={title} />, { membership: restrictedTo("title:read", "title:update", "settlement:read") });
    expect(await screen.findByRole("heading", { level: 2, name: "Documentos (2)" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Anexar documento" })).toBeEnabled();
    for (const menu of screen.getAllByRole("button", { name: /^Ações do documento/ })) {
      await userEvent.click(menu);
      expect((await screen.findAllByRole("menuitem")).length).toBeGreaterThan(0);
      expect(screen.queryByRole("menuitem", { name: "Editar campos" })).not.toBeInTheDocument();
      expect(screen.queryByRole("menuitem", { name: "Substituir arquivo" })).not.toBeInTheDocument();
      expect(screen.queryByRole("menuitem", { name: /Desvincular/ })).not.toBeInTheDocument();
      await userEvent.keyboard("{Escape}");
    }
  });

  it("lets a settlement:create member change and unlink account documents", async () => {
    serveDocuments(() => documentsOf({ settlements: [] }));
    renderPage(<DocumentsSection title={title} />, { membership: restrictedTo("title:read", "settlement:read", "settlement:create") });
    await userEvent.click(await screen.findByRole("button", { name: /^Ações do documento/ }));
    expect(await screen.findByRole("menuitem", { name: "Editar campos" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Substituir arquivo" })).toBeInTheDocument();
    expect(screen.getByRole("menuitem", { name: "Desvincular desta conta" })).toBeInTheDocument();
  });

  it("keeps the open dialog of a document when reading the documents again fails", async () => {
    serveDocuments(() => documentsOf({ settlements: [] }));
    const { queryClient } = renderPage(<DocumentsSection title={title} />);
    await userEvent.click(await screen.findByRole("button", { name: /^Ações do documento/ }));
    await userEvent.click(await screen.findByRole("menuitem", { name: "Editar campos" }));
    const dialog = await screen.findByRole("dialog");
    await failTheReread(queryClient, "/titles/:id/documents");
    expect(dialog).toBeInTheDocument();
  });

  it("is silent for a payroll account without Folha but keeps the indicators", () => {
    renderPage(
      <DocumentsSection
        title={{ ...title, documents_restricted: true, payroll: true, indicators: { missing_receipt: true, missing_invoice: true, receipt_mismatch: false } }}
      />,
      { membership: restrictedTo("title:read", "settlement:read") },
    );
    expect(screen.queryByRole("heading", { name: /Documentos/ })).not.toBeInTheDocument();
    expect(screen.queryByText(/Os documentos desta conta/)).not.toBeInTheDocument();
    const list = screen.getByRole("list", { name: "Pendências de documentos" });
    expect(within(list).getByText("Sem nota fiscal")).toBeInTheDocument();
    expect(within(list).getByText("Sem comprovante em alguma baixa")).toBeInTheDocument();
  });

  it.each([
    { used: true, changes: false },
    { used: false, changes: true },
  ])("lets the proof of a refund of a reversed baixa change only while no refund was made on it: %o", async ({ used, changes }) => {
    const link = { ...aProof().links[0], settlement_reversed: true, proves_refund: used };
    serveDocuments(() =>
      documentsOf({ own: [], settlements: [aSettlementBlock({ reversed: true, documents: [aProof({ refund: true, links: [link] })] })] }),
    );
    renderPage(<DocumentsSection title={title} />);
    await userEvent.click(await screen.findByRole("button", { name: /^Ações do documento/ }));
    await screen.findByRole("menuitem", { name: /^Ver/ });
    expect(screen.queryAllByRole("menuitem", { name: "Substituir arquivo" })).toHaveLength(changes ? 1 : 0);
  });

  it("disables attaching at 10 documents with its reason", async () => {
    const many = Array.from({ length: 10 }, (_, index) => aDocument({ id: `d${index}`, original_name: `n${index}.pdf` }));
    serveDocuments(() => documentsOf({ own: many, settlements: [] }));
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByText("Esta conta já tem 10 documentos.")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Anexar documento" })).toBeDisabled();
  });

  it("searches by the original name", async () => {
    const docs = ["recibo_joao.pdf", "boleto.pdf", "nota.xml", "foto.jpg"].map((name, index) => aDocument({ id: `d${index}`, original_name: name }));
    serveDocuments(() => documentsOf({ own: docs, settlements: [] }));
    renderPage(<DocumentsSection title={title} />);
    await userEvent.type(await screen.findByRole("searchbox", { name: "Buscar por nome ou descrição" }), "João");
    expect(screen.getByText("recibo_joao.pdf")).toBeInTheDocument();
    expect(screen.queryByText("boleto.pdf")).not.toBeInTheDocument();
  });

  it("names the baixa of a comprovante with its date and parcela", async () => {
    serveDocuments(() => documentsOf({ own: [], settlements: [aSettlementBlock({ documents: [aProof()] })] }));
    renderPage(
      <DocumentsSection title={{ ...title, settlements: [{ id: SETTLEMENT, settled_on: "2026-11-13", installment_number: 2, receipt_missing: false }] }} />,
    );
    expect(await screen.findByText("Baixa de 13/11/2026, parcela 2")).toBeInTheDocument();
  });

  it("links a nota fiscal that was already imported and finds a document by its description", async () => {
    serveDocuments(() =>
      documentsOf({
        own: [
          aDocument({ id: "a", original_name: "a.pdf", fiscal_invoice_id: "inv9", type: "nota_fiscal" }),
          aDocument({ id: "b", original_name: "b.pdf", type: "outro", description: "Contrato de safra" }),
          aDocument({ id: "c", original_name: "c.pdf", type: "outro" }),
          aDocument({ id: "d", original_name: "d.pdf", type: "outro" }),
        ],
        settlements: [],
      }),
    );
    renderPage(<DocumentsSection title={title} />);
    expect(await screen.findByRole("link", { name: "Notas fiscais" })).toHaveAttribute("href", "/fiscal/notas/inv9");
    await userEvent.type(screen.getByRole("searchbox", { name: "Buscar por nome ou descrição" }), "safra");
    expect(screen.getByText("b.pdf")).toBeInTheDocument();
    expect(screen.queryByText("c.pdf")).not.toBeInTheDocument();
  });

  it("draws no Comprovante line in the blocks for a compensation or a payroll conta without Folha", async () => {
    const { TitlePage } = await import("@/features/finance/components/title-page");
    const { aSettlement, aTitle } = await import("@/features/finance/test/factories");
    const { serveTitle } = await import("@/features/finance/test/helpers");
    setViewportWidth(1000);
    const offset = { id: "o1", contract_id: "c1", sale_id: "s1" };
    const base = aTitle({
      has_settlements: true,
      settlements: [aSettlement({ id: "s-pay" }), aSettlement({ id: "s-off", kind: "offset", offset, account_id: null, account_name: null })],
    });
    serveTitle(() => base);
    serveDocuments(() => documentsOf());
    renderPage(<TitlePage id={base.id} kind="payable" />);
    await screen.findByRole("heading", { level: 2, name: "Baixas" });
    expect(screen.getAllByText("Comprovante", { selector: "dt" })).toHaveLength(1);
  });

  it("draws none for a payroll conta without Folha", async () => {
    const { TitlePage } = await import("@/features/finance/components/title-page");
    const { aSettlement, aTitle } = await import("@/features/finance/test/factories");
    const { serveTitle } = await import("@/features/finance/test/helpers");
    setViewportWidth(1000);
    const payroll = { ...aTitle({ has_settlements: true, settlements: [aSettlement()] }), documents_restricted: true, payroll: true };
    serveTitle(() => payroll);
    renderPage(<TitlePage id={payroll.id} kind="payable" />, { membership: restrictedTo("title:read", "settlement:read") });
    await screen.findByRole("heading", { level: 2, name: "Baixas" });
    expect(screen.queryByText("Comprovante", { selector: "dt" })).not.toBeInTheDocument();
  });
});
