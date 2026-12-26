#let tree = json(bytes(sys.inputs.tree))
#let meta = json(bytes(sys.inputs.meta))
#let picture(file, width, height) = image(file.data, format: if file.png { "png" } else { "jpg" }, width: width, height: height, fit: "stretch")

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
#let rule-color = rgb(187, 187, 187)
#let band-fill = rgb(243, 243, 243)

// The template editor's page repeats this program's measures: see "The editor's page" in docs/templates.md before changing one.
#let text-width = 160mm
#let page-margin = 25mm
#let footer-gap = 4mm
#let below-footer = 10mm
#let box-inset = 8pt
#let signatures-gap = 24pt
#let closing-gap = 12pt
#let lines-kept-whole = 5
#let narrowest-column = 11mm
#let largest-logo = (width: 45mm, height: 18mm)
#let logo-gap = 12pt
#let widest-glyph = 2.1
#let most-spaced-bytes = 500

#set text(
  font: families.at(tree.style.font),
  size: 10.5pt,
  fill: ink,
  overhang: false,
)
#set par(leading: space.leading, spacing: gap(6pt))

#let alignment(name) = if name == "center" { center } else if name == "right" { right } else { left }

#let flag(flags, value) = calc.rem(calc.quo(flags, value), 2) == 1

#let marked(flags, bold, body) = text(
  weight: if flag(flags, 1) or bold { "bold" } else { "regular" },
  style: if flag(flags, 2) { "oblique" } else { "normal" },
  body,
)

#let blank(flags, bold, width, color) = context {
  let full = measure(marked(flags, bold, "000000000000")).width
  box(width: calc.min(full, width), height: 0.8em, stroke: (bottom: 0.5pt + color))
}

#let parts-of(run) = if type(run) == array and type(run.at(0)) == array { run.at(0) } else { () }

#let wide-words(sequence, bold, width) = {
  let lengths = (:)
  for run in sequence {
    for part in parts-of(run) {
      if type(part) == array {
        let word = str(part.at(1))
        lengths.insert(word, lengths.at(word, default: 0) + part.at(0).len())
      }
    }
  }
  let room = width / text.size
  let widths = (:)
  for run in sequence {
    for part in parts-of(run) {
      if type(part) == array {
        let word = str(part.at(1))
        if lengths.at(word) * widest-glyph > room {
          let piece = measure(marked(run.at(1), bold, part.at(0))).width
          widths.insert(word, widths.at(word, default: 0pt) + piece)
        }
      }
    }
  }
  let wide = widths.pairs().filter(((word, total)) => total > width).map(((word, total)) => word)
  let spaced = wide.map(word => lengths.at(word)).sum(default: 0) <= most-spaced-bytes
  wide.map(word => (word, spaced)).to-dict()
}

#let letter = regex("^[\\p{L}\\p{N}]")
#let break-between(before, after, spaced) = if spaced and before.contains(letter) and after.contains(letter) {
  h(0.001pt)
} else {
  "\u{200B}"
}

#let split-word(word, spaced) = {
  if not spaced { return word.clusters().join("\u{200B}") }
  let before = none
  for cluster in word.clusters() {
    if before != none { break-between(before, cluster, spaced) }
    cluster
    before = cluster
  }
}

#let run-parts(run, bold, width, wide, last) = {
  let parts = ()
  for part in parts-of(run) {
    if type(part) == str {
      parts.push(part)
      continue
    }
    let (piece, word) = (part.at(0), str(part.at(1)))
    if word not in wide {
      parts.push(piece)
      continue
    }
    let spaced = wide.at(word)
    let clusters = piece.clusters()
    if last.at(0) == word { parts.push(break-between(last.at(1), clusters.first(), spaced)) }
    last = (word, clusters.last())
    let whole = part.len() > 2 and measure(marked(run.at(1), bold, piece)).width <= width
    parts.push(if whole { piece } else { split-word(piece, spaced) })
  }
  (parts.join(), last)
}

#let run-content(run, bold, inverse, body) = {
  let flags = run.at(1)
  let highlighted = flag(flags, 8)
  let body = marked(flags, bold, if highlighted and inverse { text(fill: ink, body) } else { body })
  if flag(flags, 4) { body = underline(body) }
  if highlighted { body = highlight(fill: highlight-fill, body) }
  body
}

#let run-line(sequence, bold, inverse, width, wide) = {
  let last = (none, none)
  for run in sequence {
    if type(run) == int {
      linebreak()
    } else if run.at(0) == none {
      blank(run.at(1), bold, width, if inverse { white } else { ink })
    } else if type(run.at(0)) == str {
      run-content(run, bold, inverse, run.at(0))
    } else {
      let (body, end) = run-parts(run, bold, width, wide, last)
      last = end
      run-content(run, bold, inverse, body)
    }
  }
}

#let runs(sequence, bold: false, inverse: false, width: text-width) = if sequence.any(run => parts-of(run).len() > 0) {
  context run-line(sequence, bold, inverse, width, wide-words(sequence, bold, width))
} else {
  run-line(sequence, bold, inverse, width, (:))
}

#let line-runs(sequence, ..options) = if sequence.len() == 0 { [~] } else { runs(sequence, ..options) }

#let markers = meta.at("markers", default: false)

#let marker(index) = if markers { context [#metadata((block: index, page: here().page())) <block>] }

#let reserve(space) = if space > 0pt {
  text(top-edge: "baseline", "\u{2060}")
  box(width: 0pt, height: space, baseline: space)
}

#let above-paragraph(data) = {
  let first = tree.blocks.find(item => item.at("closing", default: false))
  if first != none and first.index == data.index and data.runs.len() > 0 {
    calc.max(closing-gap, gap(6pt))
  } else {
    gap(6pt)
  }
}

#let paragraph(data, width, whole: false, reserved: 0pt) = {
  set par(justify: data.align == "justify")
  block(
    breakable: not whole,
    sticky: data.at("closing", default: false),
    above: above-paragraph(data),
    below: gap(6pt),
    width: 100%,
    align(alignment(data.align))[#marker(data.index)#line-runs(data.runs, width: width)#reserve(reserved)],
  )
}

#let heading-block(data, width) = {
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
    align(alignment(data.align))[#marker(data.index)#line-runs(data.runs, bold: true, width: width)],
  )
}

#let list-block(data, width, reserved: 0pt) = {
  set par(justify: data.align == "justify")
  let numbered = data.style == "numbered"
  let label = if numbered { [#data.items.len().] } else { [•] }
  let last = data.items.len() - 1
  let items = data.items.enumerate().map(((index, item)) => align(alignment(data.align), {
    if item.any(run => parts-of(run).len() > 0) {
      context runs(item, width: width - 6mm - measure(label).width)
    } else {
      runs(item)
    }
    if index == last { reserve(reserved) }
  }))
  block(above: gap(6pt), below: gap(6pt), width: 100%)[
    #marker(data.index)
    #if numbered {
      enum(numbering: "1.", indent: 0pt, body-indent: 6mm, spacing: gap(6pt), ..items)
    } else {
      list(marker: [•], indent: 0pt, body-indent: 6mm, spacing: gap(6pt), ..items)
    }
  ]
}

#let table-widths(columns, width) = {
  let total = columns.map(column => column.width).sum()
  let shares = columns.map(column => width * column.width / total)
  let narrow = shares.filter(share => share < narrowest-column)
  if narrow.len() == 0 { return shares }
  let scale = (width - narrowest-column * narrow.len()) / (width - narrow.sum())
  shares.map(share => if share < narrowest-column { narrowest-column } else { share * scale })
}

#let narrow-columns(data, widths, padding) = {
  for value in data.widest {
    let needed = measure(marked(value.flags, false, value.text)).width
    if needed > widths.at(value.column) - padding * 2 {
      [#metadata((narrow: value.path, refused: value.refused)) <block>]
    }
  }
}

#let table-block(data, width, height) = block(width: 100%, above: gap(8pt), below: gap(8pt), context {
  set par(justify: false)
  let padding = (x: 1.5mm, top: gap(4pt), bottom: gap(5.5pt))
  let widths = table-widths(data.columns, width)
  let filled = data.header_row and data.look != "lines"
  let hairline = 0.5pt + rule-color

  let cell-body(r, c) = {
    let header = data.header_row and r == 0
    let inverse = header and filled
    set text(fill: if inverse { white } else if header { accent } else { ink })
    set par(justify: data.columns.at(c).align == "justify")
    line-runs(data.rows.at(r).at(c), bold: header, inverse: inverse, width: widths.at(c) - padding.x * 2)
  }
  let row-height(r) = calc.max(..range(widths.len()).map(c => measure(
    width: widths.at(c),
    block(width: 100%, inset: padding, cell-body(r, c)),
  ).height))

  let header-height = if data.header_row { row-height(0) } else { 0pt }
  let repeated = data.header_row and header-height <= height / 3
  let used = if repeated { header-height } else { 0pt }
  let room = height - used - 2pt

  let row(r) = {
    let header = data.header_row and r == 0
    let whole = row-height(r) <= room
    range(widths.len()).map(c => table.cell(
      breakable: not whole,
      fill: if header and filled {
        accent
      } else if data.look == "bands" and calc.odd(r) != data.header_row {
        band-fill
      } else {
        none
      },
      align: alignment(data.columns.at(c).align) + top,
      stroke: if data.look == "grid" {
        hairline
      } else if header {
        (bottom: 1pt + accent)
      } else {
        (bottom: hairline)
      },
      if r == 0 and c == 0 {
        marker(data.index)
        if markers { narrow-columns(data, widths, padding.x) }
        cell-body(r, c)
      } else {
        cell-body(r, c)
      },
    ))
  }

  let rows = range(data.rows.len()).map(row)
  table(
    columns: widths,
    inset: padding,
    stroke: none,
    ..if repeated { (table.header(repeat: true, ..rows.first()),) } else { rows.first() },
    ..rows.slice(1).flatten(),
  )
})

#let picture-block(data, width, height) = {
  let (across, down) = (data.width * 1mm, data.height * 1mm)
  let scale = calc.min(1, width / across, (height - 1pt) / down)
  block(breakable: false, above: gap(8pt), below: gap(8pt), width: 100%, align(alignment(data.align))[
    #marker(data.index)
    #picture(sys.inputs.files.at(data.file), across * scale, down * scale)
  ])
}

#let signature-slot(line-data, width) = block(width: 100%)[
  #v(28pt)
  #line(length: 100%, stroke: 0.5pt + ink)
  #align(center, text(size: 8.5pt, runs(line-data.label, bold: true, width: width)))
  #align(center, text(size: 7pt, runs(line-data.caption, width: width)))
]

#let signature-block(lines) = {
  let width = (text-width - 20pt * (lines.len() - 1)) / lines.len()
  block(breakable: false, above: signatures-gap, width: 100%)[
    #marker("signatures")
    #grid(columns: (1fr,) * lines.len(), column-gutter: 20pt, ..lines.map(line-data => signature-slot(line-data, width)))
    #marker("signatures_end")
  ]
}

#let last-text(data, width, height) = context {
  let closing = tree.blocks.filter(item => item.at("closing", default: false))
  let ending = block(width: 100%, {
    for item in closing { paragraph(item, text-width) }
    signature-block(tree.signatures)
  })
  let boxed = width < text-width
  let before = if closing.len() == 0 { signatures-gap } else { above-paragraph(closing.first()) }
  let space = measure(width: text-width, ending).height + if boxed {
    calc.max(before, gap(12pt)) + box-inset
  } else {
    before
  }
  let reserved = if space > height / 2 { 0pt } else { space }
  if data.type == "list" {
    list-block(data, width, reserved: reserved)
  } else {
    let kept = measure(range(lines-kept-whole).map(line => [x]).join(linebreak())).height
    let whole = measure(width: width, paragraph(data, width)).height <= kept + 0.1pt
    paragraph(data, width, whole: whole, reserved: reserved)
  }
  v(-reserved)
}

#let body-block(data, width, height) = if data.type == "heading" {
  heading-block(data, width)
} else if data.at("last_text", default: false) {
  last-text(data, width, height)
} else if data.type == "list" {
  list-block(data, width)
} else if data.type == "table" {
  table-block(data, width, height)
} else if data.type == "picture" {
  picture-block(data, width, height)
} else {
  paragraph(data, width)
}

#let section-block(data, height) = block(
  width: 100%,
  above: gap(12pt),
  below: gap(12pt),
  inset: box-inset,
  stroke: 0.75pt + accent,
  data.blocks.map(item => body-block(item, text-width - box-inset * 2, height - box-inset * 2)).join(),
)

#let page-footer(page-number) = {
  set text(size: 7.5pt, fill: caption-color)
  set par(leading: 0.45em, justify: false)
  for data in tree.footer {
    block(above: 0pt, below: 0.45em, width: 100%, line-runs(data))
  }
  set text(size: 8pt)
  block(above: if tree.footer.len() > 0 { 4pt } else { 0pt }, below: 0pt, width: 100%, grid(
    columns: (1fr, auto),
    meta.number_text, page-number,
  ))
}

#let header-texts(data, width) = [
  #block(above: 0pt, below: 0pt, width: 100%, text(size: 16pt, fill: accent, line-runs(data.title, bold: true, width: width)))
  #if data.subtitle != none {
    block(above: 7pt, below: 0pt, width: 100%, text(size: 10pt, fill: caption-color, line-runs(data.subtitle, width: width)))
  }
]

#let document-header(data) = block(
  width: 100%,
  above: 0pt,
  below: 14pt,
  stroke: (bottom: 1pt + accent),
  inset: (bottom: 8pt),
  if data.logo != none {
    let scale = calc.min(largest-logo.width / data.logo.width, largest-logo.height / data.logo.height)
    let (width, height) = (data.logo.width * scale, data.logo.height * scale)
    grid(
      columns: (width, 1fr),
      column-gutter: logo-gap,
      align: left + horizon,
      picture(sys.inputs.files.at(data.logo.file), width, height),
      header-texts(data, text-width - width - logo-gap),
    )
  } else {
    header-texts(data, text-width)
  },
)

#let document-body(height) = {
  if tree.header != none { document-header(tree.header) }
  for data in tree.blocks {
    if data.type == "page_break" {
      pagebreak()
    } else if data.type == "section" {
      section-block(data, height)
    } else {
      body-block(data, text-width, height)
    }
  }
  if tree.signatures != none { signature-block(tree.signatures) }
}

#let page-number = context [Página #counter(page).display() de #counter(page).final().first()]

#set page(
  paper: "a4",
  margin: page-margin,
  footer-descent: 10.9mm,
  footer: page-footer(page-number),
)

#if tree.footer.len() == 0 {
  document-body(297mm - page-margin * 2)
} else {
  context {
    let footer-height = measure(width: text-width, page-footer([0])).height
    let bottom = calc.max(page-margin, footer-gap + footer-height + below-footer)
    set page(
      margin: (rest: page-margin, bottom: bottom),
      footer-descent: bottom - footer-height - below-footer,
    )
    document-body(297mm - page-margin - bottom)
  }
}
