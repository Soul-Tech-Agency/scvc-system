#let tree = json(bytes(sys.inputs.tree))
#let meta = json(bytes(sys.inputs.meta))

#let families = (
  dejavu_sans: "DejaVu Sans",
  liberation_sans: ("Liberation Sans", "DejaVu Sans"),
  liberation_serif: ("Liberation Serif", "DejaVu Sans"),
)
#let accent = rgb(tree.style.accent)
#let section-look = tree.style.section
#let space = (
  compact: (leading: 0.5em, factor: 0.6),
  normal: (leading: 0.65em, factor: 1.0),
  wide: (leading: 0.9em, factor: 1.5),
).at(tree.style.spacing)
#let gap(length) = length * space.factor

#let ink = rgb(17, 17, 17)
#let caption-color = rgb(85, 85, 85)
#let highlight-fill = rgb(241, 247, 242)

#set text(
  font: families.at(tree.style.font),
  size: 10.5pt,
  fill: ink,
)
#set par(leading: space.leading, spacing: gap(6pt))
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

#let paragraph(data) = {
  set par(justify: data.align == "justify")
  block(above: gap(6pt), below: gap(6pt), width: 100%, align(alignment(data.align))[#marker(data.index)#line-runs(data.runs)])
}

#let heading-block(data) = {
  let title = data.level == 1
  let ruled = title and section-look == "ruled"
  set text(size: if title { 14pt } else { 11.5pt }, fill: accent)
  set par(justify: data.align == "justify")
  block(
    sticky: true,
    above: gap(if title { 12pt } else { 10pt }),
    below: gap(if title { 8pt } else { 4pt }),
    width: 100%,
    stroke: if ruled { (bottom: 0.75pt + accent) } else { none },
    inset: if ruled { (bottom: 3pt) } else { 0pt },
    align(alignment(data.align))[#marker(data.index)#line-runs(data.runs, bold: true)],
  )
}

#let list-block(data) = {
  set par(justify: data.align == "justify")
  let items = data.items.map(item => align(alignment(data.align), runs(item)))
  block(above: gap(6pt), below: gap(6pt), width: 100%)[
    #marker(data.index)
    #if data.style == "numbered" {
      enum(numbering: "1.", indent: 0pt, body-indent: 6mm, spacing: gap(6pt), ..items)
    } else {
      list(marker: [•], indent: 0pt, body-indent: 6mm, spacing: gap(6pt), ..items)
    }
  ]
}

#let text-block(data) = if data.type == "heading" {
  heading-block(data)
} else if data.type == "list" {
  list-block(data)
} else {
  paragraph(data)
}

#let section-block(data) = block(
  width: 100%,
  above: gap(12pt),
  below: gap(12pt),
  inset: 8pt,
  stroke: 0.75pt + accent,
  data.blocks.map(text-block).join(),
)

#let signature-slot(line-data) = block(width: 100%)[
  #v(28pt)
  #line(length: 100%, stroke: 0.5pt + ink)
  #align(center, text(size: 8.5pt, runs(line-data.label, bold: true)))
  #align(center, text(size: 7pt, runs(line-data.caption)))
]

#for data in tree.blocks {
  if data.type == "page_break" {
    pagebreak()
  } else if data.type == "section" {
    section-block(data)
  } else {
    text-block(data)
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
