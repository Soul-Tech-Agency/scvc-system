import type { heicTo } from "heic-to/csp";

export const HEIC_CONVERTER_FILE = "/vendor/heic-to/1.6.7/heic-to.js";

type HeicTo = typeof heicTo;

function isHeicTo(value: unknown): value is HeicTo {
  return typeof value === "function";
}

let failures = 0;

export function heicConverterUrl(): string {
  return failures === 0 ? HEIC_CONVERTER_FILE : `${HEIC_CONVERTER_FILE}?tentativa=${failures}`;
}

async function importConverter(): Promise<unknown> {
  try {
    return await import(/* turbopackIgnore: true */ /* webpackIgnore: true */ heicConverterUrl());
  } catch (error) {
    failures += 1;
    throw error;
  }
}

export async function loadHeicTo(): Promise<HeicTo> {
  const converter = await importConverter();
  const exported: unknown = typeof converter === "object" && converter !== null ? Reflect.get(converter, "heicTo") : undefined;
  if (!isHeicTo(exported)) throw new Error("heic converter does not export heicTo");
  return exported;
}
