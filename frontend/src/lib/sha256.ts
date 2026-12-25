export async function digestHex(bytes: ArrayBuffer): Promise<string | null> {
  const subtle = typeof crypto === "undefined" ? undefined : crypto.subtle;
  if (!subtle) return null;
  try {
    const digest = await subtle.digest("SHA-256", bytes);
    return Array.from(new Uint8Array(digest), (byte) => byte.toString(16).padStart(2, "0")).join("");
  } catch {
    return null;
  }
}

export async function sha256Hex(file: Blob): Promise<string | null> {
  try {
    return await digestHex(await file.arrayBuffer());
  } catch {
    return null;
  }
}
