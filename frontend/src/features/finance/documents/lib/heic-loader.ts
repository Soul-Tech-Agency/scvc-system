import type { heicTo } from "heic-to/csp";

import { HEIC_CONVERTER_FILE } from "./third-party-licenses";

type HeicTo = typeof heicTo;

function isHeicTo(value: unknown): value is HeicTo {
  return typeof value === "function";
}

// The converter is LGPL: it stays out of the app bundles and is fetched from a stable public file
// so anyone can replace it with a modified build that exports the same heicTo function.
export async function loadHeicTo(): Promise<HeicTo> {
  const converter: unknown = await import(/* turbopackIgnore: true */ /* webpackIgnore: true */ HEIC_CONVERTER_FILE);
  const exported: unknown = typeof converter === "object" && converter !== null ? Reflect.get(converter, "heicTo") : undefined;
  if (!isHeicTo(exported)) throw new Error("heic converter does not export heicTo");
  return exported;
}
