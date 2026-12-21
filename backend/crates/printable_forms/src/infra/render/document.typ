#set text(font: "DejaVu Sans", lang: "pt", region: "BR", hyphenate: false)
#let tree = json(bytes(sys.inputs.tree))
#let meta = json(bytes(sys.inputs.meta))

#let ink = rgb(17, 17, 17)
#let caption-color = rgb(85, 85, 85)
#let highlight-fill = rgb(241, 247, 242)

#set text(size: 10.5pt, fill: ink)
#set par(leading: 0.65em, spacing: 6pt)
#set page(
  paper: "a4",
  margin: 25mm,
  footer-descent: 10.9mm,
  footer: context {
    set text(size: 8pt, fill: caption-color)
    grid(
      columns: (1fr, auto),
      meta.number_text,
      [Página #counter(page).display() de #counter(page).final().first()],
    )
  },
)

#let alignment(name) = if name == "center" { center } else if name == "right" { right } else { left }

#let flag(flags, value) = calc.rem(calc.quo(flags, value), 2) == 1

#let blank(flags, bold) = context {
  let weight = if flag(flags, 1) or bold { "bold" } else { "regular" }
  let style = if flag(flags, 2) { "oblique" } else { "normal" }
  let width = measure(text(weight: weight, style: style, "000000000000")).width
  box(width: width, height: 0.8em, stroke: (bottom: 0.5pt + ink))
}

#let run-content(run, bold) = {
  if type(run) == int {
    linebreak()
  } else if run.at(0) == none {
    blank(run.at(1), bold)
  } else {
    let flags = run.at(1)
    let body = text(
      weight: if flag(flags, 1) or bold { "bold" } else { "regular" },
      style: if flag(flags, 2) { "oblique" } else { "normal" },
      run.at(0),
    )
    if flag(flags, 4) { body = underline(body) }
    if flag(flags, 8) { body = highlight(fill: highlight-fill, body) }
    body
  }
}

#let runs(sequence, bold: false) = sequence.map(run => run-content(run, bold)).join()

#let line-runs(sequence, bold: false) = if sequence.len() == 0 { [~] } else { runs(sequence, bold: bold) }

#let markers = meta.at("markers", default: false)

#let marker(index) = if markers { context [#metadata((block: index, page: here().page())) <block>] }

#let paragraph(index, block-data) = {
  set par(justify: block-data.align == "justify")
  block(above: 6pt, below: 6pt, width: 100%, align(alignment(block-data.align))[#marker(index)#line-runs(block-data.runs)])
}

#let heading-block(index, block-data) = {
  let title = block-data.level == 1
  set text(size: if title { 14pt } else { 11.5pt })
  set par(justify: block-data.align == "justify")
  block(
    sticky: true,
    above: if title { 12pt } else { 10pt },
    below: if title { 8pt } else { 4pt },
    width: 100%,
    align(alignment(block-data.align))[#marker(index)#line-runs(block-data.runs, bold: true)],
  )
}

#let list-block(index, block-data) = {
  set par(justify: block-data.align == "justify")
  let items = block-data.items.map(item => align(alignment(block-data.align), runs(item)))
  block(above: 6pt, below: 6pt, width: 100%)[
    #marker(index)
    #if block-data.style == "numbered" {
      enum(numbering: "1.", indent: 0pt, body-indent: 6mm, spacing: 6pt, ..items)
    } else {
      list(marker: [•], indent: 0pt, body-indent: 6mm, spacing: 6pt, ..items)
    }
  ]
}

#let signature-slot(line-data) = block(width: 100%)[
  #v(28pt)
  #line(length: 100%, stroke: 0.5pt + ink)
  #align(center, text(size: 8.5pt, runs(line-data.label, bold: true)))
  #align(center, text(size: 7pt, runs(line-data.caption)))
]

#for (index, block-data) in tree.blocks.enumerate() {
  if block-data.type == "page_break" {
    pagebreak()
  } else if block-data.type == "heading" {
    heading-block(index, block-data)
  } else if block-data.type == "list" {
    list-block(index, block-data)
  } else {
    paragraph(index, block-data)
  }
}

#if tree.signatures != none {
  let lines = tree.signatures
  block(breakable: false, above: 24pt, width: 100%)[
    #marker("signatures")
    #grid(columns: (1fr,) * lines.len(), column-gutter: 20pt, ..lines.map(signature-slot))
    #marker("signatures_end")
  ]
}
