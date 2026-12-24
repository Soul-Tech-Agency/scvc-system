import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { notify } from "@/lib/notify";
import { URL_OF } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { server } from "@/test/msw/server";
import { PART_SIZE, serveUploads, type UploadServer } from "@/test/msw/uploads";
import { resetNavigation } from "@/test/navigation";
import { renderInCompany } from "@/test/render";
import { fileOf, shortenPartRetries } from "@/test/uploads";

import { PARTNER_CONTRACT_ID, aLoad, aPartnerContract, anAttachment } from "../test/factories";
import { servePartnerContract } from "../test/serve";
import { PartnerContractPage } from "./partner-contract-page";

vi.mock("next/navigation", async () => (await import("@/test/navigation")).nextNavigationMock);
vi.mock("@/lib/api/upload-release", () => ({ isReleased: () => true }));
vi.setConfig({ testTimeout: 30_000 });

let api: UploadServer;
let posts: number;
let loads: unknown[];
let loadReply: () => Response;

beforeEach(() => {
  resetNavigation();
  shortenPartRetries();
  setActiveCompanyId("0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10");
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  servePartnerContract(aPartnerContract({ loads: [aLoad()] }));
  api = serveUploads();
  posts = 0;
  loads = [];
  loadReply = () => HttpResponse.json({ data: anAttachment({ id: "n1" }) });
  server.use(
    rawHttp.post(URL_OF(`/partner-contracts/${PARTNER_CONTRACT_ID}/attachments`), () => {
      posts += 1;
      return HttpResponse.json({ data: anAttachment({ id: "n1" }) }, { status: 201 });
    }),
    rawHttp.patch(URL_OF(`/partner-contracts/${PARTNER_CONTRACT_ID}/attachments/n1`), async ({ request }) => {
      loads.push(await request.json());
      return loadReply();
    }),
  );
});

async function openSheet(files: File[]) {
  renderInCompany(<PartnerContractPage id={PARTNER_CONTRACT_ID} />);
  await userEvent.click((await screen.findAllByRole("button", { name: "Adicionar notas" }))[0]);
  const sheet = await screen.findByRole("dialog", { name: "Adicionar notas do sócio" });
  const input = [...sheet.querySelectorAll<HTMLInputElement>("input[type=file]")].at(-1);
  if (!input) throw new Error("no file input");
  await userEvent.setup({ applyAccept: false }).upload(input, files);
  return sheet;
}

async function chooseLoad(sheet: HTMLElement) {
  await userEvent.click(within(sheet).getByRole("combobox", { name: "Carga de danfe.pdf" }));
  await userEvent.click((await screen.findAllByRole("option"))[1]);
}

describe("partner contract's notes in parts", () => {
  it("names the row after the file, continues after a drop and links the load chosen", async () => {
    const success = vi.spyOn(notify, "success");
    api.failPart = ({ n }) => (n > 1 ? "network" : null);
    const sheet = await openSheet([fileOf(2 * PART_SIZE, "danfe.pdf")]);
    expect(within(sheet).getByText("Notas: 1 de 10")).toBeInTheDocument();
    await chooseLoad(sheet);
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar" }));
    expect(await within(sheet).findByText("Envio interrompido em 50%.")).toBeInTheDocument();
    expect(api.opens[0].input).toMatchObject({
      purpose: "finance_partner_contract_attachment",
      target: { partner_contract_id: PARTNER_CONTRACT_ID },
    });
    api.failPart = () => null;
    await userEvent.click(within(sheet).getByRole("button", { name: "Tentar de novo o envio de danfe.pdf" }));
    await waitFor(() => expect(success).toHaveBeenCalledWith("Nota enviada."));
    expect(posts).toBe(1);
    expect(loads).toEqual([{ withdrawal_id: aLoad().withdrawal_id }]);
  });

  it("does not send the note again when only the load failed", async () => {
    const problem = vi.spyOn(notify, "error");
    loadReply = () => HttpResponse.json({ error: { code: "internal", message: "x", field: null } }, { status: 500 });
    const sheet = await openSheet([fileOf(600, "danfe.pdf")]);
    await chooseLoad(sheet);
    await userEvent.click(within(sheet).getByRole("button", { name: "Enviar" }));
    await waitFor(() =>
      expect(problem).toHaveBeenCalledWith('Nota enviada, mas a carga não foi definida. Use "Mudar a carga" na lista de notas.'),
    );
    await waitFor(() => expect(sheet).not.toBeInTheDocument());
    expect(posts).toBe(1);
  });

  it("refuses a file that is not a note on the device", async () => {
    const sheet = await openSheet([fileOf(600, "nota.txt", "text/plain")]);
    expect(within(sheet).getByText("Envie a nota em PDF ou foto (JPG, PNG ou WEBP).")).toBeInTheDocument();
    expect(within(sheet).getByRole("button", { name: "Enviar" })).toBeDisabled();
  });
});
