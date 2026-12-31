import type { ChangeEvent } from "react";

const REFUSED = /[^ -ÿ]/u;
const UNSEEN = /^[\p{C}\p{Z}\p{M}]$/u;

const PLAIN: readonly [RegExp, string][] = [
  [/[\u201c\u201d\u201e\u201f]/g, '"'],
  [/[\u2018\u2019\u201a\u201b]/g, "'"],
  [/[\u2010-\u2015\u2212]/g, "-"],
  [/\u2026/g, "..."],
];

export function plainText(text: string): string {
  return PLAIN.reduce((plain, [from, to]) => plain.replace(from, to), text.normalize("NFC"));
}

export function refusedCharacter(text: string): string | null {
  const refused = REFUSED.exec(text)?.[0];
  if (refused === undefined) return null;
  if (!UNSEEN.test(refused)) return refused;
  return `U+${(refused.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(4, "0")}`;
}

export function sentLength(text: string): number {
  return [...text.trim()].length;
}

export function writePlain({ target, nativeEvent }: ChangeEvent<HTMLTextAreaElement>): string {
  const plain = plainText(target.value);
  if (plain !== target.value && !(nativeEvent as InputEvent).isComposing) {
    const caret = plainText(target.value.slice(0, target.selectionStart)).length;
    target.value = plain;
    target.setSelectionRange(caret, caret);
  }
  return target.value;
}
