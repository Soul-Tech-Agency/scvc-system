export const IDENTIFIER_COPIED = "Identificador copiado.";

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

export function copyIdentifier(id: string): Promise<boolean> {
  return copyText(id);
}
