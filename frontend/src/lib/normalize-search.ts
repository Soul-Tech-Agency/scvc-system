export const SEARCH_MAX_LENGTH = 200;

const CONTROL_CHARACTERS = /\p{Cc}/gu;
const REPEATED_SPACES = / {2,}/g;

export function normalizeSearch(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLocaleLowerCase("pt-BR").trim();
}

export function cleanSearch(text: string): string {
  const trimmed = text.replace(CONTROL_CHARACTERS, " ").replace(REPEATED_SPACES, " ").trim();
  return Array.from(trimmed).slice(0, SEARCH_MAX_LENGTH).join("").trim();
}
