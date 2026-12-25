export type ExternalUrl = { href: string; host: string };

const UNSAFE = /[\s\\\p{C}]/u;
const ADDRESS_IN_TEXT = /https?:\/\/[^\s<>"]+/giu;
const TRAILING = /[.,;:!?)\]}'»”]+$/u;

export function parseExternalUrl(text: string): ExternalUrl | null {
  const address = text.trim();
  if (!/^https?:\/\//i.test(address) || UNSAFE.test(address)) return null;
  let url: URL;
  try {
    url = new URL(address);
  } catch {
    return null;
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") return null;
  if (url.hostname === "" || url.username !== "" || url.password !== "") return null;
  return { href: url.href, host: url.host };
}

export type TextPart = { text: string; url: ExternalUrl | null };

export function splitLinks(text: string): TextPart[] {
  const parts: TextPart[] = [];
  let end = 0;
  for (const match of text.matchAll(ADDRESS_IN_TEXT)) {
    const address = match[0].replace(TRAILING, "");
    const url = parseExternalUrl(address);
    if (!url) continue;
    if (match.index > end) parts.push({ text: text.slice(end, match.index), url: null });
    parts.push({ text: address, url });
    end = match.index + address.length;
  }
  if (end < text.length) parts.push({ text: text.slice(end), url: null });
  return parts;
}
