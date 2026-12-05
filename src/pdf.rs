//! A printable PDF of a card set: first every question, then (from a new
//! page) every answer, so you can practise on paper. Written by hand with
//! the PDF's built-in Helvetica fonts; pictures are embedded.

use crate::model::{self, Card, CardSet, Kind};
use std::io::Write;
use std::path::Path;

const PAGE_W: f32 = 595.0; // A4 in points
const PAGE_H: f32 = 842.0;
const MARGIN: f32 = 56.0;
const TEXT_W: f32 = PAGE_W - 2.0 * MARGIN;

// Helvetica and Helvetica-Bold widths (1/1000 em) for the characters 32..=126.
const HELV: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556,
    556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778,
    722, 667, 611, 722, 667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222,
    500, 222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const HELV_BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556,
    556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667, 611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778,
    722, 667, 611, 722, 667, 944, 667, 667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278,
    556, 278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

/// The byte for a character in the fonts' WinAnsi encoding (`?` when it has none).
fn win_ansi(c: char) -> u8 {
    match c {
        ' '..='~' => c as u8,
        '\u{a0}'..='\u{ff}' => c as u32 as u8,
        '€' => 0x80,
        '‚' => 0x82,
        '„' => 0x84,
        '…' => 0x85,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '–' => 0x96,
        '—' => 0x97,
        '™' => 0x99,
        '→' | '⇒' => b'>',
        '✔' | '✓' => b'x',
        '\t' => b' ',
        _ => b'?',
    }
}

fn char_w(b: u8, bold: bool) -> f32 {
    let t = if bold { &HELV_BOLD } else { &HELV };
    let w = match b {
        32..=126 => t[(b - 32) as usize],
        0x85 | 0x97 => 1000,
        0x91 | 0x92 => 222,
        0x93 | 0x94 => 333,
        0x95 => 350,
        0x96 => 556,
        0xc0..=0xdf => 722,
        _ => 556,
    };
    w as f32 / 1000.0
}

fn text_w(s: &[u8], size: f32, bold: bool) -> f32 {
    s.iter().map(|b| char_w(*b, bold)).sum::<f32>() * size
}

/// Break text into lines that fit `width` (long words are cut).
fn wrap(text: &str, size: f32, bold: bool, width: f32) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line: Vec<u8> = Vec::new();
        for word in para.split(' ') {
            let w: Vec<u8> = word.chars().map(win_ansi).collect();
            let mut cand = line.clone();
            if !cand.is_empty() {
                cand.push(b' ');
            }
            cand.extend_from_slice(&w);
            if text_w(&cand, size, bold) <= width || line.is_empty() && text_w(&w, size, bold) <= width {
                line = cand;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            // A word longer than the line: cut it.
            let mut piece = Vec::new();
            for b in w {
                piece.push(b);
                if text_w(&piece, size, bold) > width {
                    let last = piece.pop().unwrap_or(b' ');
                    out.push(std::mem::take(&mut piece));
                    piece.push(last);
                }
            }
            line = piece;
        }
        out.push(line);
    }
    out
}

fn pdf_string(s: &[u8]) -> String {
    let mut o = String::from("(");
    for &b in s {
        match b {
            b'(' | b')' | b'\\' => {
                o.push('\\');
                o.push(b as char);
            }
            32..=126 => o.push(b as char),
            _ => o.push_str(&format!("\\{b:03o}")),
        }
    }
    o.push(')');
    o
}

struct Picture {
    w: u32,
    h: u32,
    data: Vec<u8>, // zlib-compressed RGB
}

struct Writer {
    pages: Vec<String>,
    cur: String,
    y: f32,
    pictures: Vec<Picture>,
    /// Pictures used on each page (index into `pictures`).
    page_pics: Vec<Vec<usize>>,
    cur_pics: Vec<usize>,
    title: String,
}

impl Writer {
    fn new(title: &str) -> Writer {
        Writer { pages: Vec::new(), cur: String::new(), y: PAGE_H - MARGIN, pictures: Vec::new(), page_pics: Vec::new(), cur_pics: Vec::new(), title: title.into() }
    }

    fn new_page(&mut self) {
        if !self.cur.is_empty() || !self.pages.is_empty() || self.y < PAGE_H - MARGIN {
            self.finish_page();
        }
        self.y = PAGE_H - MARGIN;
    }

    fn finish_page(&mut self) {
        let n = self.pages.len() + 1;
        let footer: Vec<u8> = format!("{}  ·  page {n}", self.title).chars().map(win_ansi).collect();
        let fw = text_w(&footer, 8.5, false);
        self.cur.push_str(&format!(
            "BT /F1 8.5 Tf 0.45 0.47 0.52 rg {:.2} {:.2} Td {} Tj ET\n",
            (PAGE_W - fw) / 2.0,
            MARGIN / 2.0,
            pdf_string(&footer)
        ));
        self.pages.push(std::mem::take(&mut self.cur));
        self.page_pics.push(std::mem::take(&mut self.cur_pics));
        self.y = PAGE_H - MARGIN;
    }

    fn room(&mut self, h: f32) {
        if self.y - h < MARGIN {
            self.finish_page();
        }
    }

    /// Wrapped text at an indent.
    fn text(&mut self, text: &str, size: f32, bold: bool, indent: f32, gray: f32) {
        let lead = size * 1.32;
        for line in wrap(text, size, bold, TEXT_W - indent) {
            self.room(lead);
            self.y -= lead;
            if !line.is_empty() {
                self.cur.push_str(&format!(
                    "BT /{} {size} Tf {gray} {gray} {gray} rg {:.2} {:.2} Td {} Tj ET\n",
                    if bold { "F2" } else { "F1" },
                    MARGIN + indent,
                    self.y + size * 0.25,
                    pdf_string(&line)
                ));
            }
        }
    }

    fn gap(&mut self, h: f32) {
        self.y -= h;
    }

    fn rule(&mut self) {
        self.room(6.0);
        self.cur.push_str(&format!(
            "0.82 0.85 0.9 RG 0.6 w {MARGIN} {:.2} m {:.2} {:.2} l S\n",
            self.y - 3.0,
            PAGE_W - MARGIN,
            self.y - 3.0
        ));
        self.y -= 6.0;
    }

    fn picture(&mut self, name: &str, indent: f32) {
        if name.contains(['/', '\\']) {
            return;
        }
        let Ok(img) = image::open(model::pictures_dir().join(name)) else { return };
        let img = img.thumbnail(700, 700).to_rgb8();
        let (w, h) = (img.width(), img.height());
        if w == 0 || h == 0 {
            return;
        }
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        if z.write_all(img.as_raw()).is_err() {
            return;
        }
        let Ok(data) = z.finish() else { return };
        let max_h = 150.0;
        let max_w = TEXT_W - indent;
        let k = (max_h / h as f32).min(max_w / w as f32).min(1.0);
        let (dw, dh) = (w as f32 * k, h as f32 * k);
        self.room(dh + 6.0);
        self.y -= dh + 4.0;
        let idx = self.pictures.len();
        self.pictures.push(Picture { w, h, data });
        self.cur_pics.push(idx);
        self.cur.push_str(&format!("q {dw:.2} 0 0 {dh:.2} {:.2} {:.2} cm /Im{idx} Do Q\n", MARGIN + indent, self.y));
        self.y -= 2.0;
    }

    fn finish(mut self) -> Vec<u8> {
        if !self.cur.is_empty() || self.pages.is_empty() {
            self.finish_page();
        }
        // Objects: 1 catalog, 2 pages, 3 font, 4 bold font, then pictures, then page + content pairs.
        let mut objs: Vec<Vec<u8>> = Vec::new();
        let n_pics = self.pictures.len();
        let first_page = 5 + n_pics;
        let kids: Vec<String> = (0..self.pages.len()).map(|i| format!("{} 0 R", first_page + 2 * i)).collect();
        objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
        objs.push(format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), self.pages.len()).into_bytes());
        objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_vec());
        objs.push(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>".to_vec());
        for p in &self.pictures {
            let mut o = format!(
                "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                p.w,
                p.h,
                p.data.len()
            )
            .into_bytes();
            o.extend_from_slice(&p.data);
            o.extend_from_slice(b"\nendstream");
            objs.push(o);
        }
        for (i, content) in self.pages.iter().enumerate() {
            let pics: String = self.page_pics[i].iter().map(|k| format!("/Im{k} {} 0 R ", 5 + k)).collect();
            let xobj = if pics.is_empty() { String::new() } else { format!("/XObject << {pics}>> ") };
            objs.push(
                format!(
                    "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> {xobj}>> /Contents {} 0 R >>",
                    first_page + 2 * i + 1
                )
                .into_bytes(),
            );
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            let _ = z.write_all(content.as_bytes());
            let data = z.finish().unwrap_or_default();
            let mut o = format!("<< /Length {} /Filter /FlateDecode >>\nstream\n", data.len()).into_bytes();
            o.extend_from_slice(&data);
            o.extend_from_slice(b"\nendstream");
            objs.push(o);
        }
        let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objs.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(o);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
        out
    }
}

fn letter(i: usize) -> char {
    (b'A' + (i % 26) as u8) as char
}

/// Answer texts as printed: keep labels the answers already have, else add A), B)...
fn printed_choices(c: &Card) -> Vec<String> {
    let texts: Vec<&str> = c.choices.iter().map(|x| x.text.as_str()).collect();
    let order: Vec<usize> = (0..texts.len()).collect();
    let shown = model::shown_choices(&texts, &order);
    let labelled = model::labelled_choices(&texts);
    shown
        .iter()
        .enumerate()
        .map(|(i, s)| if labelled { s.clone() } else { format!("{}) {}", letter(i), s) })
        .collect()
}

/// The right-hand items of a matching card in a fixed mixed order.
fn match_order(c: &Card) -> Vec<usize> {
    let n = c.pairs.len();
    let mut order: Vec<usize> = (0..n).rev().collect();
    if n > 3 {
        order.rotate_left(1);
    }
    order
}

pub fn export_pdf(set: &CardSet, path: &Path) -> Result<usize, String> {
    let mut cards: Vec<&Card> = set.store.cards.iter().collect();
    cards.sort_by_key(|c| c.number);
    let mut w = Writer::new(&set.name);

    // Part 1: the questions.
    w.text(&set.name, 20.0, true, 0.0, 0.12);
    w.text(&format!("Questions  ·  {} cards  ·  the answers start on a new page", cards.len()), 10.5, false, 0.0, 0.45);
    w.gap(6.0);
    for c in &cards {
        w.room(60.0);
        w.rule();
        w.text(&format!("{}.  {}", c.number, c.title.trim()), 12.5, true, 0.0, 0.12);
        if !c.front.trim().is_empty() {
            w.text(c.front.trim(), 11.0, false, 16.0, 0.15);
        }
        if let Some(img) = &c.image {
            w.picture(img, 16.0);
        }
        match c.kind {
            Kind::Basic => {}
            Kind::Choice => {
                w.text("Which are right?", 9.5, false, 16.0, 0.45);
                for line in printed_choices(c) {
                    w.text(&format!("[  ]  {line}"), 11.0, false, 24.0, 0.15);
                }
            }
            Kind::Match => {
                w.text("Match each item on the left with one on the right.", 9.5, false, 16.0, 0.45);
                let order = match_order(c);
                for (i, p) in c.pairs.iter().enumerate() {
                    w.text(&format!("{}.  {}", i + 1, p.left), 11.0, false, 24.0, 0.15);
                }
                w.gap(2.0);
                for (k, j) in order.iter().enumerate() {
                    w.text(&format!("{})  {}", letter(k).to_ascii_lowercase(), c.pairs[*j].right), 11.0, false, 24.0, 0.15);
                }
            }
        }
        w.gap(8.0);
    }

    // Part 2: the answers, from a new page.
    w.new_page();
    w.text(&format!("{}: answers", set.name), 20.0, true, 0.0, 0.12);
    w.gap(6.0);
    for c in &cards {
        w.room(44.0);
        w.rule();
        w.text(&format!("{}.  {}", c.number, c.title.trim()), 12.5, true, 0.0, 0.12);
        match c.kind {
            Kind::Basic => {
                let a = if c.back.trim().is_empty() { "(no answer written)" } else { c.back.trim() };
                w.text(a, 11.0, false, 16.0, 0.15);
            }
            Kind::Choice => {
                let printed = printed_choices(c);
                let right: Vec<&String> = printed.iter().zip(&c.choices).filter(|(_, ch)| ch.correct).map(|(p, _)| p).collect();
                if right.is_empty() {
                    w.text("None of them is right.", 11.0, false, 16.0, 0.15);
                }
                for r in right {
                    w.text(&format!("x  {r}"), 11.0, false, 16.0, 0.15);
                }
            }
            Kind::Match => {
                let order = match_order(c);
                for (i, p) in c.pairs.iter().enumerate() {
                    let k = order.iter().position(|j| *j == i).unwrap_or(i);
                    w.text(
                        &format!("{} - {}   ({} > {})", i + 1, letter(k).to_ascii_lowercase(), p.left, p.right),
                        11.0,
                        false,
                        16.0,
                        0.15,
                    );
                }
            }
        }
        w.gap(6.0);
    }
    let bytes = w.finish();
    let tmp = path.with_extension("pdf-part");
    std::fs::write(&tmp, &bytes).map_err(|e| format!("Could not write the file: {e}"))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not write the file: {e}")
    })?;
    Ok(cards.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Store;

    #[test]
    fn questions_then_answers_on_a_new_page() {
        let set = CardSet { name: "Sample cards".into(), created: 1.0, store: Store::samples() };
        let dir = std::env::temp_dir().join(format!("lc-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sample.pdf");
        export_pdf(&set, &path).unwrap();
        let b = std::fs::read(&path).unwrap();
        assert!(b.starts_with(b"%PDF-1.4"));
        assert!(b.ends_with(b"%%EOF\n"));
        let text = String::from_utf8_lossy(&b);
        assert!(text.matches("/Type /Page ").count() >= 2, "questions and answers on separate pages");
        if let Some(out) = std::env::var_os("LC_PDF_OUT") {
            let _ = std::fs::copy(&path, out);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wrapping_and_encoding() {
        let lines = wrap("a² + b² = c² in a right triangle — with “quotes”", 11.0, false, 120.0);
        assert!(lines.len() > 1);
        assert!(lines.iter().all(|l| text_w(l, 11.0, false) <= 120.0 + 0.01));
        assert_eq!(win_ansi('²'), 0xb2);
        assert_eq!(pdf_string(b"a(b)\\"), "(a\\(b\\)\\\\)");
    }
}
