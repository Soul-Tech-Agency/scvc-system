const TEXT_MAX_LENGTH = 10_000;
const LINE_MAX_LENGTH = 200;

export const TEXT_TOO_LONG = "Use no máximo 10.000 caracteres.";

export function isTooLong(text: string): boolean {
  return Array.from(text.trim()).length > TEXT_MAX_LENGTH;
}

export function shortText(text: string): string {
  if (text.length <= LINE_MAX_LENGTH) return text;
  const characters = Array.from(text);
  return characters.length > LINE_MAX_LENGTH ? `${characters.slice(0, LINE_MAX_LENGTH).join("")}…` : text;
}
