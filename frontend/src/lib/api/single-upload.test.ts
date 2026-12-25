import { HttpResponse, http } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { previewXml } from "@/features/finance/documents/api/documents";
import { validateImport } from "@/features/payroll/api/imports";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";

const CUT = "O envio foi interrompido. Verifique a conexão e envie o arquivo de novo.";
const file = new File(["x"], "arquivo.xml");

const sends = [
  { name: "the NF-e XML preview", path: "/documents/xml-preview", send: () => previewXml(file) },
  {
    name: "payroll's spreadsheet import",
    path: "/payroll/imports",
    send: () => validateImport({ file, competence: "2026-11", runType: "monthly", columns: null }),
  },
];

beforeEach(() => {
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
});

describe.each(sends)("a single request that is cut: $name", ({ path, send }) => {
  it("asks to send the file again", async () => {
    server.use(http.post(`${API_URL}${path}`, () => HttpResponse.error()));
    await expect(send()).rejects.toMatchObject({ code: "network", message: CUT });
  });

  it("keeps the API's own answers", async () => {
    server.use(
      http.post(`${API_URL}${path}`, () =>
        HttpResponse.json({ error: { code: "invalid", message: "Arquivo inválido.", field: "file" } }, { status: 422 }),
      ),
    );
    await expect(send()).rejects.toMatchObject({ status: 422, message: "Arquivo inválido." });
  });
});
