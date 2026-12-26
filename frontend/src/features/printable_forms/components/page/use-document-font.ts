"use client";

import { useQuery } from "@tanstack/react-query";

import { formsKeys } from "../../api/keys";
import type { DocumentFont } from "../../api/types";

type FontFiles = { family: string; files: Record<"regular" | "bold" | "italic" | "boldItalic", string> };

export const DOCUMENT_FONTS: Record<DocumentFont, FontFiles> = {
  dejavu_sans: {
    family: "Documento DejaVu Sans",
    files: { regular: "DejaVuSans", bold: "DejaVuSans-Bold", italic: "DejaVuSans-Oblique", boldItalic: "DejaVuSans-BoldOblique" },
  },
  liberation_sans: {
    family: "Documento Liberation Sans",
    files: { regular: "LiberationSans-Regular", bold: "LiberationSans-Bold", italic: "LiberationSans-Italic", boldItalic: "LiberationSans-BoldItalic" },
  },
  liberation_serif: {
    family: "Documento Liberation Serif",
    files: { regular: "LiberationSerif-Regular", bold: "LiberationSerif-Bold", italic: "LiberationSerif-Italic", boldItalic: "LiberationSerif-BoldItalic" },
  },
};

async function loadDocumentFont(font: DocumentFont): Promise<boolean> {
  if (typeof FontFace === "undefined") return true;
  const { family, files } = DOCUMENT_FONTS[font];
  const faces = [
    new FontFace(family, `url(/fonts/documents/${files.regular}.ttf)`),
    new FontFace(family, `url(/fonts/documents/${files.bold}.ttf)`, { weight: "700" }),
    new FontFace(family, `url(/fonts/documents/${files.italic}.ttf)`, { style: "italic" }),
    new FontFace(family, `url(/fonts/documents/${files.boldItalic}.ttf)`, { weight: "700", style: "italic" }),
  ];
  for (const face of await Promise.all(faces.map((face) => face.load()))) document.fonts.add(face);
  return true;
}

export function useDocumentFont(font: DocumentFont) {
  const query = useQuery({
    queryKey: [...formsKeys.all, "font", font],
    queryFn: () => loadDocumentFont(font),
    staleTime: Infinity,
    gcTime: Infinity,
  });
  return { ready: query.isSuccess, failed: query.isError, retry: () => void query.refetch() };
}
