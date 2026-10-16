import { describe, expect, it } from "vitest";

import { installNodeMultipart } from "./node-multipart";

describe("installNodeMultipart", () => {
  it("lets a request carry a file in a multipart body and read it back", async () => {
    await installNodeMultipart();
    const body = new FormData();
    body.append("password", "segredo");
    body.append("file", new File([new Uint8Array([1, 2, 3])], "certificado.pfx", { type: "application/x-pkcs12" }));

    const request = new Request("http://localhost/fiscal-profile/certificate", { method: "POST", body });
    const read = await request.formData();

    expect(request.headers.get("content-type")).toMatch(/^multipart\/form-data; boundary=/);
    expect(read.get("password")).toBe("segredo");
    const file = read.get("file");
    expect(file).toBeInstanceOf(File);
    expect(file instanceof File ? file.name : null).toBe("certificado.pfx");
    expect(file instanceof File ? (await file.arrayBuffer()).byteLength : 0).toBe(3);
  });
});
