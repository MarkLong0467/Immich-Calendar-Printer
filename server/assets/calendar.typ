// Kinfolio calendar page template.
// The server passes everything in /data.json; geometry is in millimetres.
#let d = json("/data.json")
#let mm(v) = v * 1mm
#let W = mm(d.full_w)
#let H = mm(d.full_h)
#let b = mm(d.bleed)
#let pw = mm(d.trim_w)
#let ph = mm(d.trim_h)

#let plum = rgb("#3d1d4f")
#let ink = rgb("#1d1a22")
#let mute = rgb("#6b6474")
#let coral = rgb("#e4572e")
#let gridline = rgb("#ddd5e3")
#let weekend = rgb(236, 226, 242, 140)

#set page(width: W, height: H, margin: 0pt)
#set text(font: "Figtree", fill: ink, hyphenate: false)
#set par(leading: 0.2em)

// Place content with its text baseline at (x, y).
#let at(x, y, body) = place(top + left, dx: x, dy: y, text(top-edge: "baseline", bottom-edge: "baseline", body))
#let at-right(x, y, body) = place(top + right, dx: -(W - x), dy: y, text(top-edge: "baseline", bottom-edge: "baseline", body))

// The page's photos, one per layout slot. White shows through the gaps.
#let photos(p, empty-fill, empty-ink) = {
  for sl in p.slots {
    let (x, y, w, h) = (mm(sl.x), mm(sl.y), mm(sl.w), mm(sl.h))
    if sl.photo != none {
      place(top + left, dx: x, dy: y, image(sl.photo, width: w, height: h, fit: "cover"))
    } else {
      place(top + left, dx: x, dy: y, rect(width: w, height: h, fill: empty-fill))
      if d.preview {
        place(top + left, dx: x, dy: y + h / 2 - ph * 0.01, box(width: w, align(center, text(fill: empty-ink, size: ph * if p.gaps { 0.014 } else { 0.02 }, weight: 600, sl.hint))))
      }
    }
  }
}

// A page heading in its chosen style.
#let heading-text(t, size, fill) = {
  if t.style == "script" { text(font: "Great Vibes", size: size * 1.3, fill: fill, t.text) }
  else if t.style == "caps" { text(weight: 700, size: size * 0.72, tracking: 0.12em, fill: fill, upper(t.text)) }
  else { text(font: "DM Serif Display", size: size, fill: fill, t.text) }
}

// `body(fill)` in dark ink, or in white with a soft dark halo so it reads on photos.
#let inked(dark, body) = {
  if dark { return body(ink) }
  let r = ph * 0.0016
  box({
    for (dx, dy) in ((r, r), (-r, r), (r, -r), (-r, -r), (0pt, r * 2), (r * 2, r * 2)) {
      place(top + left, dx: dx, dy: dy, body(black.transparentize(78%)))
    }
    body(white)
  })
}

// Places a heading on the page's photo area, at the chosen spot.
#let on-photos(p, body) = {
  let spot = (
    "top-left": top + left, "top-right": top + right, "bottom-left": bottom + left,
    "bottom-right": bottom + right, "centre": horizon + center, "label": horizon + center,
  ).at(p.title.pos)
  // text_box: the photo area inside the printer's safe lines (worked out by the server).
  let t = p.text_box
  let pad = pw * 0.02
  place(top + left, dx: mm(t.x), dy: mm(t.y), box(width: mm(t.w), height: mm(t.h), inset: pad, align(spot, body)))
}

// The heading in a solid box: plum with white text, or white with plum.
#let label-box(t, size, body) = {
  let (bg, fg) = if t.dark { (white, plum) } else { (plum, white) }
  box(fill: bg, inset: (x: size * 0.6, y: size * 0.45), body(fg))
}

// The page's background, from y down (0 when photos don't cover the top).
#let background(p, y: 0pt) = {
  if p.custom_bg == none {
    if p.bg != none { place(top + left, dy: y, image(p.bg, width: W, height: H - y, fit: "stretch")) }
  } else if p.custom_fit == "cover" {
    // Sized to the whole page, even where photos cover the top.
    place(top + left, image(p.custom_bg, width: W, height: H, fit: "cover"))
  } else if p.custom_fit == "stretch" {
    place(top + left, dy: y, image(p.custom_bg, width: W, height: H - y, fit: "stretch"))
  } else {
    // Inside the trim line, so nothing is cut off.
    let y = calc.max(y, b)
    place(top + left, dx: b, dy: y, image(p.custom_bg, width: pw, height: b + ph - y, fit: "contain"))
  }
}

#let cover(p) = {
  if p.framed { background(p) }
  photos(p, plum, white.transparentize(30%))
  let t = p.title
  let year(fill, size) = text(font: "DM Serif Display", fill: fill, size: size, str(d.year))
  if t.pos == "standard" {
    let a = p.area
    if not t.dark {
      place(top + left, dx: mm(a.x), dy: mm(a.y + a.h * 0.45), rect(width: mm(a.w), height: mm(a.h * 0.55), fill: gradient.linear(rgb(25, 10, 35, 0), rgb(25, 10, 35, 184), dir: ttb)))
    }
    let fill = if t.dark { ink } else { white }
    let x = b + pw * 0.08
    at(x, b + ph * 0.92, year(fill, ph * 0.15))
    at(x, b + ph * 0.92 - ph * 0.15, heading-text(t, ph * 0.042, fill))
  } else {
    let body(fill) = stack(spacing: ph * 0.025, ..if t.text != "" { (heading-text(t, ph * 0.045, fill),) }, year(fill, ph * 0.1))
    on-photos(p, if t.pos == "label" { label-box(t, ph * 0.03, body) } else { inked(t.dark, body) })
  }
}

// One key date: coloured dot, label wrapping under itself.
#let event-body(label, colour, muted, width, fs) = block(width: width, par(hanging-indent: fs * 0.75, {
  box(baseline: -fs * 0.3, circle(radius: fs * 0.22, fill: rgb(colour)))
  h(fs * 0.31)
  text(size: fs, weight: if muted { 500 } else { 600 }, fill: if muted { mute } else { ink }, label)
}))

// All of a day's key dates, shrinking the text until every one fits the cell.
#let day-events(events, width, avail, fs) = context {
  if events.len() == 0 { return }
  let gap(f) = f * 0.28
  let total(f) = {
    let hs = events.map(e => measure(event-body(e.label, e.colour, e.muted, width, f)).height)
    hs.sum() + gap(f) * (events.len() - 1)
  }
  let scales = (1, 0.92, 0.84, 0.76, 0.68, 0.6, 0.52, 0.44)
  let k = scales.find(k => total(fs * k) <= avail)
  let f = fs * if k == none { scales.last() } else { k }
  block(width: width, height: avail, clip: true, stack(spacing: gap(f), ..events.map(e => event-body(e.label, e.colour, e.muted, width, f))))
}

// The dashed trim line, in the preview only.
#let trim-guide() = if d.preview and d.bleed > 0 {
  place(top + left, dx: b, dy: b, rect(width: pw, height: ph, stroke: (paint: rgb(228, 87, 46, 230), thickness: 0.3mm, dash: "dashed")))
}

// A month's photos, and its heading when that sits on them.
#let month-photos(p) = {
  if p.gaps and not p.framed { place(top + left, rect(width: W, height: mm(p.photo_h), fill: white)) }
  photos(p, rgb("#efe8f3"), rgb("#9a86ab"))
  let t = p.title
  if t.pos != "standard" {
    let size = ph * if t.pos == "label" { 0.034 } else { 0.068 }
    let body(fill) = heading-text(t, size, fill)
    on-photos(p, if t.pos == "label" { label-box(t, size, body) } else { inked(t.dark, body) })
  }
}

// A month's heading band and date grid, from p.grid_top down.
#let month-dates(p) = {
  let g = p.geo
  let mg = mm(g.mg)
  let x0 = b + mg
  let x1 = b + pw - mg
  let ty = mm(p.ty)

  if p.bg != none or p.custom_bg != none {
    let px = x0 - pw * 0.018
    let py = mm(p.grid_top) + ph * 0.022
    place(top + left, dx: px, dy: py, rect(
      width: x1 - x0 + pw * 0.036,
      height: mm(g.g_bot) - py + pw * 0.018,
      radius: pw * 0.015,
      fill: white.transparentize(if d.strength == "bold" { 20% } else { 10% }),
    ))
  }

  let t = p.title
  if t.pos == "standard" {
    at(x0, ty, heading-text(t, ph * 0.046, plum))
  } else {
    // The heading is on the photos; the month's name still goes above the grid.
    at(x0, ty, text(font: "DM Serif Display", fill: plum, size: ph * if p.compact { 0.028 } else { 0.046 }, p.name))
  }
  at-right(x1, ty, text(fill: mute, size: ph * 0.017, weight: 600, p.right))

  let hTop = ty + ph * 0.02
  let hH = ph * 0.024
  let gTop = hTop + hH
  let cw = (x1 - x0) / 7
  let ch = mm(g.ch)
  let ns = mm(g.ns)
  let fs = mm(g.fs)

  for (i, name) in d.dow.enumerate() {
    at(x0 + cw * i + 1.4mm, hTop + hH * 0.62, text(fill: mute, size: ph * 0.0115, weight: 700, name))
  }

  for (r, week) in p.weeks.enumerate() {
    for (c, cell) in week.enumerate() {
      let x = x0 + cw * c
      let y = gTop + ch * r
      if cell.day != none {
        if cell.weekend { place(top + left, dx: x, dy: y, rect(width: cw, height: ch, fill: weekend)) }
        place(top + left, dx: x + 1.4mm, dy: y + 1.2mm, text(size: ns, weight: 700, fill: if cell.holiday { coral } else { ink }, top-edge: "cap-height", bottom-edge: "baseline", str(cell.day)))
        let ey = 1.2mm + ns + 0.9mm
        place(top + left, dx: x + 1.4mm, dy: y + ey, day-events(cell.events, cw - 2.6mm, ch - ey - 0.8mm, fs))
      }
      place(top + left, dx: x, dy: y, rect(width: cw, height: ch, stroke: 0.25mm + gridline))
    }
  }
}

// One page a month: photos on top, dates below.
#let month(p) = {
  background(p, y: if p.framed { 0pt } else { mm(p.photo_h) })
  month-photos(p)
  month-dates(p)
  trim-guide()
}

// Two pages a month: the photo page hangs above the wire, the dates page below.
#let photo-page(p) = {
  if p.framed { background(p) }
  month-photos(p)
  trim-guide()
}
#let dates-page(p) = {
  background(p)
  month-dates(p)
  trim-guide()
}

#if d.spread and d.preview and d.pages.at(0).kind == "month" {
  // Preview: the month as it hangs, with the wire between the two pages.
  let p = d.pages.at(0)
  let wire = ph * 0.02
  page(height: 2 * H + wire, stack(
    block(width: W, height: H, clip: true, photo-page(p)),
    block(width: W, height: wire, fill: rgb("#8a8293"), align(horizon, line(length: 100%, stroke: (paint: rgb("#ddd5e3"), thickness: 0.6mm, dash: (1.2mm, 1.6mm))))),
    block(width: W, height: H, clip: true, dates-page(p)),
  ))
} else {
  for (i, p) in d.pages.enumerate() {
    if i > 0 { pagebreak() }
    if p.kind == "cover" { cover(p) }
    else if d.spread { photo-page(p); pagebreak(); dates-page(p) }
    else { month(p) }
  }
  if d.spread and not d.preview {
    // The back of the last sheet, left blank.
    pagebreak()
    place(top + left, rect(width: W, height: H, fill: white))
  }
}
