import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { useState } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { seriousAxeViolations } from "@/test/axe";
import { parseMultipart, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { PART_SIZE, serveUploads, type UploadServer } from "@/test/msw/uploads";
import { renderWithProviders } from "@/test/render";
import { fileOf, gate, shortenPartRetries } from "@/test/uploads";

import { sendContractAttachment } from "../api/contract-attachments";
import type { SignedCopiesSource } from "../lib/signed-copies-source";
import { sendServiceAttachment } from "../service-contracts/api/attachments";
import { SignedCopiesSheet } from "./signed-copies-sheet";

vi.mock("@/lib/api/upload-release", () => ({ isReleased: () => true }));

const COMPANY = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10";
const OTHER = "0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a11";
const refresh = vi.fn(async () => undefined);

const source: SignedCopiesSource = {
  id: "c1",
  number: "004/2026",
  attachments: [],
  updatePermission: "contract:update",
  purpose: "finance_contract_attachment",
  fetchFile: () => Promise.reject(new Error("unused")),
  send: (file, options) => sendContractAttachment("c1", file, options),
  remove: () => Promise.resolve(),
  refresh,
};

function Host({ of }: { of: SignedCopiesSource }) {
  const [open, setOpen] = useState(true);
  return (
    <>
      <h1>Contrato</h1>
      {open ? null : <p>fechada</p>}
      <SignedCopiesSheet contract={of} source={of} existing={0} open={open} onOpenChange={setOpen} />
    </>
  );
}

let api: UploadServer;
let forms: ParsedForm[];
let replies: (() => Response)[];

beforeEach(() => {
  shortenPartRetries();
  setActiveCompanyId(COMPANY);
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  refresh.mockClear();
  api = serveUploads();
  forms = [];
  replies = [];
  const attach = async ({ request }: { request: Request }) => {
    forms.push(parseMultipart(await request.text(), request.headers.get("Content-Type") ?? ""));
    return (replies.shift() ?? (() => HttpResponse.json({ data: { id: "a1" } }, { status: 201 })))();
  };
  server.use(
    rawHttp.post(`${API_URL}/contracts/:id/attachments`, attach),
    rawHttp.post(`${API_URL}/service-contracts/:id/attachments`, attach),
  );
});

async function start(files: File[], of: SignedCopiesSource = source) {
  renderWithProviders(<Host of={of} />);
  const sheet = await screen.findByRole("dialog", { name: "Adicionar vias assinadas" });
  const input = [...sheet.querySelectorAll<HTMLInputElement>("input[type=file]")].at(-1);
  if (!input) throw new Error("no file input");
  await userEvent.upload(input, files);
  await userEvent.click(within(sheet).getByRole("button", { name: "Enviar" }));
  return sheet;
}

const rows = (sheet: HTMLElement) => within(within(sheet).getByRole("list", { name: "Arquivos escolhidos" })).getAllByRole("listitem");

describe("SignedCopiesSheet sending in parts", () => {
  it("shows the progress, the size sent and the deadline, then closes and reads the list again", async () => {
    const last = gate();
    api.onPart = ({ n }) => (n >= 5 ? last.wait : undefined);
    const sheet = await start([fileOf(7 * PART_SIZE, "contrato.pdf")]);

    expect(await within(sheet).findByText("Enviando… 57%")).toBeInTheDocument();
    expect(within(sheet).getByText("4,0 de 7,0 MB")).toBeInTheDocument();
    expect(within(sheet).getByText("Pode ser continuado até 27/11 às 14:30.")).toBeInTheDocument();
    expect(within(sheet).getByText("Aguarde o envio terminar.")).toBeInTheDocument();
    expect(within(sheet).getByRole("button", { name: "Cancelar" })).toBeDisabled();
    expect(await seriousAxeViolations(sheet, { modalOpen: true })).toEqual([]);

    last.open();
    expect(await screen.findByText("fechada")).toBeInTheDocument();
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(forms).toHaveLength(1);
    expect(forms[0].has("upload_id")).toBe(true);
    expect(forms[0].has("file")).toBe(false);
    expect(forms[0].get("file_name")).toBe("contrato.pdf");
  });

  it("shows no percentage before part 1 passed, nor a deadline for a file of one part", async () => {
    const first = gate();
    api.onPart = () => first.wait;
    const sheet = await start([fileOf(500, "pequeno.pdf")]);
    expect(await within(sheet).findByText("Conferindo o arquivo…")).toBeInTheDocument();
    await waitFor(() => expect(api.partCalls).toHaveLength(1));
    expect(sheet).not.toHaveTextContent("%");
    expect(sheet).not.toHaveTextContent("Pode ser continuado");
    first.open();
    await screen.findByText("fechada");
  });

  it("keeps the parts of an interrupted file, continues with Tentar de novo and moves the focus", async () => {
    api.failPart = ({ n }) => (n > 3 ? { status: 503, code: "timeout", message: "x" } : null);
    const sheet = await start([fileOf(5 * PART_SIZE, "contrato.pdf")]);

    expect(await within(sheet).findByText("Envio interrompido em 60%.")).toBeInTheDocument();
    expect(
      within(sheet).getByText(
        "O que já foi enviado fica guardado. Toque em Tentar de novo. Se fechar a página, escolha o mesmo arquivo até 27/11 às 14:30 para continuar de onde parou.",
      ),
    ).toBeInTheDocument();
    expect(within(sheet).getByText("1 arquivo com envio interrompido. Tente de novo ou cancele.")).toBeInTheDocument();
    expect(
      within(sheet).getByText("O envio de PDF 1 foi interrompido em 60%. Você pode tentar de novo."),
    ).toHaveAttribute("role", "alert");
    expect(within(sheet).queryByRole("button", { name: /Remover da lista/ })).not.toBeInTheDocument();
    expect(await seriousAxeViolations(sheet, { modalOpen: true })).toEqual([]);

    const last = gate();
    api.failPart = () => null;
    api.partCalls.length = 0;
    api.onPart = () => last.wait;
    await userEvent.click(within(sheet).getByRole("button", { name: "Tentar de novo o envio de PDF 1" }));
    expect(await within(sheet).findAllByText("Continuando o envio de PDF 1 de onde parou (60%).")).not.toHaveLength(0);
    expect(within(sheet).getByRole("button", { name: "Cancelar envio de PDF 1" })).toHaveFocus();
    last.open();
    await screen.findByText("fechada");
    expect(api.partCalls.map((call) => call.n).sort()).toEqual([4, 5]);
  });

  it("continues by itself when the connection comes back after the retries ran out", async () => {
    let down = true;
    api.failPart = ({ n }) => (n > 1 && down ? "network" : null);
    const sheet = await start([fileOf(2 * PART_SIZE, "contrato.pdf")]);
    await within(sheet).findByText("Envio interrompido em 50%.");
    down = false;
    window.dispatchEvent(new Event("online"));
    await screen.findByText("fechada");
  });

  it("warns before leaving with an interrupted file and does not discard it on the server", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const sheet = await start([fileOf(2 * PART_SIZE, "contrato.pdf")]);
    await within(sheet).findByText("Envio interrompido em 50%.");

    await userEvent.click(within(sheet).getByRole("button", { name: "Cancelar" }));
    const ask = await screen.findByRole("alertdialog", { name: "Sair sem terminar o envio?" });
    expect(ask).toHaveTextContent(
      "PDF 1 fica guardado até 27/11 às 14:30. Para continuar, abra esta tela de novo e escolha o mesmo arquivo.",
    );
    expect(within(ask).getByRole("button", { name: "Voltar" })).toHaveFocus();
    await userEvent.click(within(ask).getByRole("button", { name: "Sair desta tela" }));
    await screen.findByText("fechada");
    expect(api.canceled).toEqual([]);
  });

  it("waits for the answer about leaving before it continues by itself", async () => {
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const sheet = await start([fileOf(2 * PART_SIZE, "contrato.pdf")]);
    await within(sheet).findByText("Envio interrompido em 50%.");
    await userEvent.click(within(sheet).getByRole("button", { name: "Cancelar" }));
    const ask = await screen.findByRole("alertdialog", { name: "Sair sem terminar o envio?" });
    api.failPart = () => null;
    api.opens.length = 0;
    act(() => {
      window.dispatchEvent(new Event("online"));
      document.dispatchEvent(new Event("visibilitychange"));
    });
    await act(() => new Promise((resolve) => setTimeout(resolve, 80)));
    expect(api.opens).toEqual([]);
    await userEvent.click(within(ask).getByRole("button", { name: "Voltar" }));
    await screen.findByText("fechada");
    expect(forms).toHaveLength(1);
  });

  it("keeps the company the sheet opened with for the queue and for canceling", async () => {
    const hold = gate();
    api.onPart = ({ n }) => (n > 1 ? hold.wait : undefined);
    const sheet = await start([1, 2, 3].map((seed) => fileOf(2 * PART_SIZE, `via-${seed}.pdf`, "application/pdf", seed)));
    await waitFor(() => expect(within(sheet).getAllByText("Enviando… 50%")).toHaveLength(2));
    act(() => setActiveCompanyId(OTHER));
    await userEvent.click(within(sheet).getByRole("button", { name: "Cancelar envio de PDF 1" }));
    await waitFor(() => expect(api.canceledBy).toEqual([COMPANY]));
    await waitFor(() => expect(api.opens).toHaveLength(3));
    hold.open();
    await screen.findByText("fechada");
    expect(new Set(api.opens.map((each) => each.company))).toEqual(new Set([COMPANY]));
    expect(new Set(api.partCalls.map((each) => each.company))).toEqual(new Set([COMPANY]));
  });

  it("reads the list again when it cancels a copy whose final answer was lost", async () => {
    replies = [() => HttpResponse.error()];
    const sheet = await start([fileOf(PART_SIZE, "contrato.pdf")]);
    await within(sheet).findByText("Envio interrompido em 100%.");
    expect(refresh).not.toHaveBeenCalled();
    await userEvent.click(within(sheet).getByRole("button", { name: "Cancelar envio de PDF 1" }));
    await waitFor(() => expect(refresh).toHaveBeenCalledTimes(1));
  });

  it("asks before canceling when 2 parts are stored, discards them and leaves the list", async () => {
    const hold = gate();
    api.onPart = ({ n }) => (n > 2 ? hold.wait : undefined);
    const sheet = await start([fileOf(4 * PART_SIZE, "contrato.pdf")]);
    await within(sheet).findByText("Enviando… 50%");

    await userEvent.click(within(sheet).getByRole("button", { name: "Cancelar envio de PDF 1" }));
    const ask = await screen.findByRole("alertdialog", { name: "Cancelar o envio?" });
    expect(ask).toHaveTextContent("O que já foi enviado de PDF 1 será descartado e o arquivo não será anexado.");
    expect(within(ask).getByRole("button", { name: "Voltar" })).toHaveFocus();
    await userEvent.click(within(ask).getByRole("button", { name: "Cancelar envio" }));

    await waitFor(() => expect(within(sheet).queryByRole("list", { name: "Arquivos escolhidos" })).not.toBeInTheDocument());
    expect(within(sheet).getByText("Envio cancelado.")).toHaveAttribute("role", "status");
    expect(api.canceled).toHaveLength(1);
    expect(forms).toEqual([]);
    hold.open();
  });

  it("cancels at once while only part 1 is stored", async () => {
    const hold = gate();
    api.onPart = ({ n }) => (n > 1 ? hold.wait : undefined);
    const sheet = await start([fileOf(4 * PART_SIZE, "contrato.pdf")]);
    await within(sheet).findByText("Enviando… 25%");
    await userEvent.click(within(sheet).getByRole("button", { name: "Cancelar envio de PDF 1" }));
    await waitFor(() => expect(api.canceled).toHaveLength(1));
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    hold.open();
  });

  it("does not let one refused file stop the others", async () => {
    const message = "Envie o contrato assinado em PDF ou foto (JPG, PNG ou WEBP).";
    let first: string | null = null;
    api.failPart = ({ id }) => {
      first ??= id;
      return id === first ? { status: 422, code: "invalid", message, field: "file" } : null;
    };
    const sheet = await start([fileOf(600, "a.pdf"), fileOf(700, "b.pdf"), fileOf(800, "c.pdf")]);
    await waitFor(() => expect(forms).toHaveLength(2));
    expect(within(sheet).getByText("2 de 3 arquivos enviados")).toBeInTheDocument();
    const refused = rows(sheet).filter((row) => row.dataset.uploadStatus === "refused");
    expect(refused).toHaveLength(1);
    expect(refused[0]).toHaveTextContent(message);
    expect(within(refused[0]).getAllByRole("button")).toHaveLength(1);
    expect(within(refused[0]).getByRole("button", { name: /Remover da lista/ })).toBeInTheDocument();
  });

  it("keeps the route's own message when the record refuses", async () => {
    replies = [() => HttpResponse.json({ error: { code: "attachment_limit", message: "x", field: null } }, { status: 422 })];
    const sheet = await start([fileOf(600, "a.pdf")]);
    expect(await within(sheet).findAllByText("Não enviado. Este contrato já tem 10 arquivos.")).not.toHaveLength(0);
    expect(within(sheet).queryByRole("button", { name: /Tentar de novo|Enviar de novo/ })).not.toBeInTheDocument();
  });

  it("sends again from zero when the upload expired", async () => {
    let expired = false;
    api.failPart = ({ n }) => {
      if (n !== 2 || expired) return null;
      expired = true;
      for (const session of api.sessions.values()) session.state = "expired";
      return { status: 410, code: "upload_expired", message: "x" };
    };
    const sheet = await start([fileOf(2 * PART_SIZE, "a.pdf")]);
    expect(await within(sheet).findAllByText("Não enviado. O envio expirou. Envie o arquivo de novo.")).not.toHaveLength(0);
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar de novo o envio de PDF 1" }));
    await screen.findByText("fechada");
    expect(api.sessions.size).toBe(2);
  });

  it("says why there is no room when the person has 100 MB in flight elsewhere", async () => {
    api.failOpen = [
      {
        status: 429,
        code: "upload_budget",
        message: "Você já tem 100 MB de arquivos sendo enviados. Termine ou cancele um envio e tente de novo.",
      },
    ];
    const sheet = await start([fileOf(600, "a.pdf")]);
    expect(
      await within(sheet).findByText(
        "Envios de outras companhias e de outros aparelhos também contam. Depois de cancelar, o espaço volta em alguns minutos.",
      ),
    ).toBeInTheDocument();
    await userEvent.click(within(sheet).getByRole("button", { name: "Tentar de novo o envio de PDF 1" }));
    await screen.findByText("fechada");
  });

  it("waits for the other file of the page instead of showing the 100 MB error", async () => {
    const first = gate();
    api.onPart = ({ id }) => (id.endsWith("1") ? first.wait : undefined);
    api.onOpen = (count) =>
      count === 2 ? { status: 429, code: "upload_budget", message: "Você já tem 100 MB" } : null;
    const sheet = await start([fileOf(600, "a.pdf"), fileOf(700, "b.pdf")]);
    expect(await within(sheet).findByText("Aguardando os envios anteriores terminarem")).toBeInTheDocument();
    expect(sheet).not.toHaveTextContent("Você já tem 100 MB");
    first.open();
    await screen.findByText("fechada");
    expect(forms).toHaveLength(2);
  });

  it("makes too many opens wait a minute", async () => {
    api.failOpen = [{ status: 429, code: "too_many_requests", message: "Muitas tentativas. Tente novamente mais tarde." }];
    const sheet = await start([fileOf(600, "a.pdf")]);
    expect(await within(sheet).findByText("Aguarde um minuto.")).toBeInTheDocument();
    expect(within(sheet).getByRole("button", { name: "Tentar de novo o envio de PDF 1" })).toBeDisabled();
  });

  it("opens a service contract's copy with its own purpose", async () => {
    await start([fileOf(600, "a.pdf")], {
      ...source,
      id: "s1",
      purpose: "finance_service_contract_attachment",
      send: (file, options) => sendServiceAttachment("s1", file, options),
    });
    await screen.findByText("fechada");
    expect(api.opens[0].input).toMatchObject({
      purpose: "finance_service_contract_attachment",
      target: { service_contract_id: "s1" },
    });
  });
});
