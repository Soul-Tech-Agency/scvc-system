const LINE_MAX_LENGTH = 200;

export function shortText(text: string): string {
  if (text.length <= LINE_MAX_LENGTH) return text;
  const characters = Array.from(text);
  return characters.length > LINE_MAX_LENGTH ? `${characters.slice(0, LINE_MAX_LENGTH).join("")}…` : text;
}
