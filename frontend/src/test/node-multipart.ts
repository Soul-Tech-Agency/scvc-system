export async function installNodeMultipart(): Promise<void> {
  const buffer = await import("node:buffer");
  const NodeRequest: unknown = Object.getPrototypeOf(globalThis.Request);
  const NodeFormData = (await new Response(new URLSearchParams("a=1")).formData()).constructor;
  Object.assign(globalThis, {
    Request: NodeRequest,
    FormData: NodeFormData,
    File: buffer.File,
    Blob: buffer.Blob,
  });
}
