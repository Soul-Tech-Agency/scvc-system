import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { parseMultipart, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { serveUploads, type UploadServer } from "@/test/msw/uploads";
import { fileOf } from "@/test/uploads";

import { sendPartnerAttachment } from "../partner-contracts/api/attachments";
import { sendServiceAttachment } from "../service-contracts/api/attachments";
import { sendContractAttachment } from "./contract-attachments";

const released = vi.hoisted(() => ({ on: false }));
vi.mock("@/lib/api/upload-release", () => ({ isReleased: () => released.on }));

let forms: ParsedForm[];
let bodies: string[];
let api: UploadServer;

beforeEach(() => {
  setActiveCompanyId("0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10");
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  api = serveUploads();
  forms = [];
  bodies = [];
  server.use(
    ...["contracts", "partner-contracts", "service-contracts"].map((kind) =>
      rawHttp.post(`${API_URL}/${kind}/:id/attachments`, async ({ request }) => {
        const body = await request.text();
        bodies.push(body);
        forms.push(parseMultipart(body, request.headers.get("Content-Type") ?? ""));
        return HttpResponse.json({ data: { id: "a1" } }, { status: 201 });
      }),
    ),
  );
});

describe.each([
  ["a contract", sendContractAttachment],
  ["a service contract", sendServiceAttachment],
])("the signed copy of %s", (_, send) => {
  it("goes with the file's own name, in the single request and in parts", async () => {
    released.on = false;
    await send("c1", fileOf(600, "via-assinada.pdf"));
    released.on = true;
    await send("c1", fileOf(600, "via-assinada.pdf"));

    expect(forms).toHaveLength(2);
    expect(forms[0].file()?.name).toBe("via-assinada.pdf");
    expect(forms[0].has("upload_id")).toBe(false);
    expect(forms[1].get("file_name")).toBe("via-assinada.pdf");
    expect(forms[1].has("upload_id")).toBe(true);
  });
});

describe("a partner contract's file", () => {
  it("never tells the file's own name, in the single request and in parts", async () => {
    released.on = false;
    await sendPartnerAttachment("c1", fileOf(600, "via-assinada.pdf"));
    released.on = true;
    await sendPartnerAttachment("c1", fileOf(600, "via-assinada.pdf"));

    expect(forms).toHaveLength(2);
    expect(forms[0].file()?.name).toBe("arquivo");
    expect(forms[1].get("file_name")).toBe("arquivo");
    expect(forms[1].has("upload_id")).toBe(true);
    expect(api.opens).toHaveLength(1);
    expect(JSON.stringify([bodies, api.opens])).not.toContain("via-assinada");
  });
});
