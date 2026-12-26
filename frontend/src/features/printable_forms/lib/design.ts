import type { Node as PmNode } from "prosemirror-model";

import type {
  DocumentDefinition,
  DocumentFont,
  DocumentFooter,
  DocumentHeader,
  DocumentStyle,
  FooterCompanyItem,
  SectionLook,
  Spacing,
  StylePreset,
} from "../api/types";
import { scalarLength } from "./editor/convert";
import { cleanText } from "./editor/paste";

export type Design = { style: DocumentStyle; header: DocumentHeader | null; footer: DocumentFooter | null };

export const HEADER_TITLE_MAX = 60;
export const HEADER_SUBTITLE_MAX = 120;
export const FOOTER_TEXT_MAX = 120;

export const MAX_IMAGES = 10;
export const IMAGE_WIDTH = { min: 10, max: 160, default: 80 };

const MIN_CONTRAST = 4.5;

export const PRESETS: Record<StylePreset, DocumentStyle> = {
  classico: { preset: "classico", accent: "#111111", font: "dejavu_sans", section: "plain", spacing: "normal" },
  moderno: { preset: "moderno", accent: "#1F4E8C", font: "liberation_sans", section: "ruled", spacing: "normal" },
  campo: { preset: "campo", accent: "#1F6B3A", font: "dejavu_sans", section: "boxed", spacing: "normal" },
  formal: { preset: "formal", accent: "#7A1F35", font: "liberation_serif", section: "ruled", spacing: "wide" },
};

export const PRESET_LABELS: Record<StylePreset, string> = { classico: "Clássico", moderno: "Moderno", campo: "Campo", formal: "Formal" };

export const FONT_LABELS: Record<DocumentFont, string> = {
  dejavu_sans: "DejaVu Sans",
  liberation_sans: "Liberation Sans (parecida com Arial)",
  liberation_serif: "Liberation Serif (parecida com Times)",
};

export const SECTION_LABELS: Record<SectionLook, string> = { plain: "Simples", ruled: "Com linha", boxed: "Em caixa" };
export const SPACING_LABELS: Record<Spacing, string> = { compact: "Compacto", normal: "Normal", wide: "Amplo" };

export const FOOTER_COMPANY_LABELS: Record<FooterCompanyItem, string> = {
  name: "Nome da companhia",
  document: "CPF/CNPJ",
  state_registration: "Inscrição estadual",
  address: "Endereço",
};

export const SWATCHES: readonly { name: string; value: string }[] = [
  { name: "Preto", value: "#111111" },
  { name: "Cinza", value: "#4B5563" },
  { name: "Verde", value: "#1F6B3A" },
  { name: "Azul", value: "#1F4E8C" },
  { name: "Petróleo", value: "#0F5E66" },
  { name: "Vinho", value: "#7A1F35" },
  { name: "Marrom", value: "#6B4423" },
  { name: "Roxo", value: "#4C3A8C" },
];

export function accentName(value: string): string {
  return SWATCHES.find((swatch) => swatch.value === value)?.name ?? value;
}

export function parseAccent(text: string): string | null {
  const value = text.trim().toUpperCase();
  return /^#[0-9A-F]{6}$/.test(value) ? value : null;
}

export function readableOnPaper(accent: string): boolean {
  const [red, green, blue] = [1, 3, 5].map((start) => {
    const channel = Number.parseInt(accent.slice(start, start + 2), 16) / 255;
    return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  });
  return 1.05 / (0.2126 * red + 0.7152 * green + 0.0722 * blue + 0.05) >= MIN_CONTRAST;
}

export function isAdjusted(style: DocumentStyle): boolean {
  const preset = PRESETS[style.preset];
  return style.accent !== preset.accent || style.font !== preset.font || style.section !== preset.section || style.spacing !== preset.spacing;
}

export function designFrom(definition: DocumentDefinition): Design | null {
  if (definition.format !== 2 || !definition.style) return null;
  return { style: definition.style, header: definition.header ?? null, footer: definition.footer ?? null };
}

export function designOf(doc: PmNode): Design | null {
  return doc.attrs.design as Design | null;
}

export function designFields(design: Design | null): Pick<DocumentDefinition, "format" | "style" | "header" | "footer"> {
  if (!design) return { format: 1 };
  return {
    format: 2,
    style: design.style,
    ...(design.header ? { header: design.header } : {}),
    ...(design.footer ? { footer: design.footer } : {}),
  };
}

export function newHeader(templateName: string, companyLogo: boolean): DocumentHeader {
  return { logo: { source: companyLogo ? "company" : "none" }, title: limited(templateName, HEADER_TITLE_MAX).trim(), subtitle: null };
}

export function newFooter(): DocumentFooter {
  return { company: ["name", "document"], text: null };
}

export function limited(text: string, max: number): string {
  const line = cleanText(text).replace(/\s*\n\s*/g, " ");
  return scalarLength(line) > max ? [...line].slice(0, max).join("") : line;
}
