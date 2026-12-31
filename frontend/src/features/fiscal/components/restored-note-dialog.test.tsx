import { expect, it } from "vitest";

import { anInvoice } from "@/test/factories";

import { restoredNoteLines } from "./restored-note-dialog";

const xml = new File(["<nfe/>"], "nf.xml");
const pdf = new File(["%PDF"], "nf.pdf");
const free = anInvoice({ number: "4821", direction: "received", issue: null, operation: null, operation_id: null });
const linked = { ...free, operation: "purchase", operation_id: "p1" };

const WITH_ITS_FILES = "A nota 4821 estava removida e voltou para a lista com os arquivos que já tinha.";
const CAME_BACK = "A nota 4821 estava removida e voltou para a lista.";
const UNLINKED = "Ela voltou sem vínculo.";

it.each([
  [
    "an XML it already had",
    { xml, pdf: null },
    ["xml"],
    null,
    [WITH_ITS_FILES, "O XML enviado tem o mesmo conteúdo do que a nota já tinha.", UNLINKED],
  ],
  [
    "an XML it didn't have",
    { xml, pdf: null },
    [],
    null,
    [CAME_BACK, "O XML enviado foi adicionado à nota, e os dados agora vêm dele.", UNLINKED],
  ],
  [
    "both files, both new",
    { xml, pdf },
    [],
    null,
    [
      CAME_BACK,
      "O PDF enviado foi adicionado à nota.",
      "O XML enviado foi adicionado à nota, e os dados agora vêm dele.",
      UNLINKED,
    ],
  ],
  [
    "both files, both unused",
    { xml, pdf },
    ["xml", "pdf"],
    null,
    [
      WITH_ITS_FILES,
      "O XML enviado tem o mesmo conteúdo do que a nota já tinha.",
      "O PDF enviado não foi usado: a nota continua com o PDF que já tinha.",
      UNLINKED,
    ],
  ],
  [
    "a PDF and typed data, on a note with an XML",
    { xml: null, pdf },
    ["fields"],
    true,
    [
      CAME_BACK,
      "O PDF enviado foi adicionado à nota.",
      "Os dados digitados não foram usados: os dados desta nota vêm do XML.",
      UNLINKED,
    ],
  ],
  [
    "a PDF and typed data, on a note without an XML",
    { xml: null, pdf },
    ["fields", "pdf"],
    false,
    [
      WITH_ITS_FILES,
      "O PDF enviado não foi usado: a nota continua com o PDF que já tinha.",
      "Os dados digitados não foram usados. Para mudá-los, use Editar.",
      UNLINKED,
    ],
  ],
])("says what was done with %s", (_case, sent, ignored, noteHasXml, lines) => {
  expect(restoredNoteLines(free, ignored, sent, noteHasXml)).toEqual(lines);
  expect(restoredNoteLines(linked, ignored, sent, noteHasXml)).toEqual(lines.slice(0, -1));
});

it("says only what it knows of a note the person can't see", () => {
  expect(restoredNoteLines({ id: "n1" }, ["fields"], { xml: null, pdf }, null)).toEqual([
    "Esta nota estava removida e voltou para a lista.",
    "Os dados digitados não foram usados.",
  ]);
  expect(restoredNoteLines({ id: "n1" }, [], { xml, pdf: null }, null)).toEqual([
    "Esta nota estava removida e voltou para a lista.",
  ]);
});
