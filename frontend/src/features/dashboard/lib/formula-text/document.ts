import { DOMSerializer, Schema, type Fragment, type Node as PmNode } from "prosemirror-model";

import type { FigureLeaf } from "../../api/types";
import { formulaPlainText } from "./print";
import type { FormulaPiece } from "./tokens";

export const formulaSchema = new Schema({
  nodes: {
    doc: { content: "(text | figure)*" },
    text: {},
    figure: { inline: true, atom: true, selectable: true, draggable: false, attrs: { leaf: {} }, toDOM: () => ["span"] },
  },
});

export function pieceNode(piece: FormulaPiece): PmNode {
  return typeof piece === "string" ? formulaSchema.text(piece) : formulaSchema.nodes.figure.create({ leaf: piece });
}

export function leafOfNode(node: PmNode | null | undefined): FigureLeaf | null {
  return node?.type === formulaSchema.nodes.figure ? (node.attrs.leaf as FigureLeaf) : null;
}

export function toDocument(pieces: readonly FormulaPiece[]): PmNode {
  return formulaSchema.nodes.doc.create(null, pieces.filter((piece) => piece !== "").map(pieceNode));
}

export function toPieces(content: PmNode | Fragment): FormulaPiece[] {
  const pieces: FormulaPiece[] = [];
  content.forEach((node) => pieces.push(leafOfNode(node) ?? node.text ?? ""));
  return pieces;
}

export function plainTextSerializer(nameOf: (leaf: FigureLeaf) => string): DOMSerializer {
  const serializer = new DOMSerializer({}, {});
  serializer.serializeFragment = (content) => {
    const fragment = document.createDocumentFragment();
    fragment.append(formulaPlainText(toPieces(content), nameOf));
    return fragment;
  };
  return serializer;
}
