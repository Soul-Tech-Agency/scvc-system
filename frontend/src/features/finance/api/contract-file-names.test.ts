import { HttpResponse, http as rawHttp } from "msw";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { setActiveCompanyId } from "@/lib/active-company";
import { parseMultipart, type ParsedForm } from "@/test/finance-documents/factories";
import { XhrOverFetch } from "@/test/finance-documents/xhr-over-fetch";
import { API_URL } from "@/test/msw/http";
import { server } from "@/test/msw/server";
import { serveUploads } from "@/test/msw/uploads";
import { fileOf } from "@/test/uploads";

import { sendPartnerAttachment } from "../partner-contracts/api/attachments";
import { sendServiceAttachment } from "../service-contracts/api/attachments";
import { sendContractAttachment } from "./contract-attachments";

const released = vi.hoisted(() => ({ on: false }));
vi.mock("@/lib/api/upload-release", () => ({ isReleased: () => released.on }));

let forms: ParsedForm[];

beforeEach(() => {
  setActiveCompanyId("0b6f1c3e-4a52-4f0e-9a51-6f3d2c1b7a10");
  vi.stubGlobal("XMLHttpRequest", XhrOverFetch);
  serveUploads();
  forms = [];
  server.use(
    ...["contracts", "partner-contracts", "service-contracts"].map((kind) =>
      rawHttp.post(`${API_URL}/${kind}/:id/attachments`, async ({ request }) => {
        forms.push(parseMultipart(await request.text(), request.headers.get("Content-Type") ?? ""));
        return HttpResponse.json({ data: { id: "a1" } }, { status: 201 });
      }),
    ),
  );
});

describe.each([
  ["a contract", sendContractAttachment],
  ["a partner contract", sendPartnerAttachment],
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
