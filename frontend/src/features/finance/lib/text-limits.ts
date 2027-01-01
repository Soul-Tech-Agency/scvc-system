export { shortText } from "@/lib/short-text";

const TEXT_MAX_LENGTH = 10_000;

export const TEXT_TOO_LONG = "Use no máximo 10.000 caracteres.";

export function isTooLong(text: string): boolean {
  return Array.from(text.trim()).length > TEXT_MAX_LENGTH;
}
