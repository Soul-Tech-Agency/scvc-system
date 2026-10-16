export const IDENTIFIER_COPIED = "Identificador copiado.";

export async function copyIdentifier(id: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(id);
    return true;
  } catch {
    return false;
  }
}
