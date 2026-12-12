//! Document model: paragraphs of formatted runs, the editing operations on
//! them, and undo.
//!
//! Positions are (paragraph, character) pairs. Every change is a
//! "replace a range" or "restyle a range" operation, so undo only has to store
//! the paragraphs as they were before (typing is merged into one step).

use fluxos_egui::t;
use std::sync::Arc;

/// Character formatting of a run.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fmt {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Size in points; `None` is the paragraph style's size.
    pub size: Option<f32>,
    /// 0xRRGGBB; `None` is automatic (black on the page).
    pub color: Option<u32>,
    /// Font name as in the file (kept for saving; shown with a system font).
    pub font: Option<String>,
}

/// A picture in the text: it takes the place of one character ([`OBJ`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Img {
    /// The file as it was inserted or read (kept byte for byte when saving).
    pub data: Arc<Vec<u8>>,
    /// "png" or "jpeg".
    pub ext: &'static str,
    /// Shown size in pixels at 100% (96 dpi).
    pub w: f32,
    pub h: f32,
}

impl Img {
    /// From PNG or JPEG bytes, at its natural size (no wider than `max_w`).
    pub fn from_bytes(data: Vec<u8>, max_w: f32) -> Option<Img> {
        let ext = if data.starts_with(&[0x89, b'P', b'N', b'G']) {
            "png"
        } else if data.starts_with(&[0xFF, 0xD8]) {
            "jpeg"
        } else {
            return None;
        };
        let (w, h) = fluxos_media::dimensions(&data)?;
        let (w, h) = (w.max(1) as f32, h.max(1) as f32);
        let k = if w > max_w { max_w / w } else { 1.0 };
        Some(Img { data: Arc::new(data), ext, w: w * k, h: h * k })
    }
}

/// The character an image run holds.
pub const OBJ: char = '\u{FFFC}';

/// A piece of text with one formatting. A '\n' inside is a line break
/// within the paragraph, '\t' a tab. An image run holds a single [`OBJ`].
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    pub fmt: Fmt,
    pub image: Option<Img>,
}

impl Run {
    pub fn new(text: impl Into<String>, fmt: Fmt) -> Run {
        Run { text: text.into(), fmt, image: None }
    }

    pub fn image(img: Img, fmt: Fmt) -> Run {
        Run { text: OBJ.to_string(), fmt, image: Some(img) }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PStyle {
    #[default]
    Normal,
    Title,
    /// Level 1–3.
    Heading(u8),
    Bullet,
    Number,
}

impl PStyle {
    pub const ALL: [PStyle; 7] = [PStyle::Normal, PStyle::Title, PStyle::Heading(1), PStyle::Heading(2), PStyle::Heading(3), PStyle::Bullet, PStyle::Number];

    pub fn label(self) -> &'static str {
        match self {
            PStyle::Normal => t("Normál"),
            PStyle::Title => t("Cím"),
            PStyle::Heading(1) => t("Címsor 1"),
            PStyle::Heading(2) => t("Címsor 2"),
            PStyle::Heading(_) => t("Címsor 3"),
            PStyle::Bullet => t("Felsorolás"),
            PStyle::Number => t("Számozott lista"),
        }
    }

    pub fn is_list(self) -> bool {
        matches!(self, PStyle::Bullet | PStyle::Number)
    }

    /// Default size in points.
    pub fn size(self) -> f32 {
        match self {
            PStyle::Title => 26.0,
            PStyle::Heading(1) => 16.0,
            PStyle::Heading(2) => 13.0,
            PStyle::Heading(_) => 12.0,
            _ => 11.0,
        }
    }

    /// Headings and the title are bold by default.
    pub fn bold(self) -> bool {
        matches!(self, PStyle::Heading(_))
    }

    /// Space before and after, in points.
    pub fn spacing(self) -> (f32, f32) {
        match self {
            PStyle::Title => (0.0, 12.0),
            PStyle::Heading(1) => (16.0, 6.0),
            PStyle::Heading(_) => (12.0, 4.0),
            PStyle::Bullet | PStyle::Number => (0.0, 3.0),
            PStyle::Normal => (0.0, 8.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Para {
    pub style: PStyle,
    /// List level, 0–8.
    pub level: u8,
    pub align: Align,
    /// Starts on a new page (Ctrl+Enter; `pageBreakBefore` in .docx).
    pub page_break: bool,
    /// Never empty: an empty paragraph has one empty run (its typing format).
    pub runs: Vec<Run>,
}

impl Default for Para {
    fn default() -> Self {
        Para::new(PStyle::Normal)
    }
}

impl Para {
    pub fn new(style: PStyle) -> Para {
        Para { style, level: 0, align: Align::Left, page_break: false, runs: vec![Run::new(String::new(), Fmt::default())] }
    }

    /// A paragraph of plain text in one format.
    pub fn plain(style: PStyle, text: &str) -> Para {
        let mut p = Para::new(style);
        p.runs[0].text = text.to_string();
        p
    }

    pub fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }

    /// Length in characters.
    pub fn len(&self) -> usize {
        self.runs.iter().map(|r| r.text.chars().count()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.runs.iter().all(|r| r.text.is_empty())
    }

    /// Merges neighbours with the same format and drops empty runs (one stays).
    pub fn normalize(&mut self) {
        let mut out: Vec<Run> = Vec::with_capacity(self.runs.len());
        for r in self.runs.drain(..) {
            let has = !out.is_empty();
            match out.last_mut() {
                Some(last) if last.fmt == r.fmt && last.image.is_none() && r.image.is_none() => last.text.push_str(&r.text),
                Some(last) if last.text.is_empty() && last.image.is_none() => *last = r,
                _ if r.text.is_empty() && has => {}
                _ => out.push(r),
            }
        }
        if out.is_empty() {
            out.push(Run::new(String::new(), Fmt::default()));
        }
        self.runs = out;
    }

    /// Makes a run boundary at `off` and returns the index of the run that starts there.
    fn cut(&mut self, off: usize) -> usize {
        let mut at = 0;
        for i in 0..self.runs.len() {
            let n = self.runs[i].text.chars().count();
            if off == at {
                return i;
            }
            if off < at + n {
                let b = byte_at(&self.runs[i].text, off - at);
                let tail = self.runs[i].text.split_off(b);
                let fmt = self.runs[i].fmt.clone();
                self.runs.insert(i + 1, Run::new(tail, fmt));
                return i + 1;
            }
            at += n;
        }
        self.runs.len()
    }

    /// The format of the character before `off` (at 0: of the first one) — what typing there uses.
    pub fn fmt_at(&self, off: usize) -> Fmt {
        let mut at = 0;
        for r in &self.runs {
            let n = r.text.chars().count();
            if off <= at + n && (off > at || at == 0) {
                return r.fmt.clone();
            }
            at += n;
        }
        self.runs.last().map(|r| r.fmt.clone()).unwrap_or_default()
    }

    /// Runs from `a` to `b` (characters), cloned.
    fn slice(&self, a: usize, b: usize) -> Vec<Run> {
        let mut q = self.clone();
        let e = q.cut(b);
        q.runs.truncate(e);
        let s = q.cut(a);
        q.runs.split_off(s)
    }
}

/// Byte index of character `n` in `s`.
fn byte_at(s: &str, n: usize) -> usize {
    s.char_indices().nth(n).map_or(s.len(), |(b, _)| b)
}

/// Text width (16 cm) in twips, for new tables.
pub const TEXT_TWIPS: f32 = 9072.0;

/// A top-level piece of the document. Table cells hold paragraphs only.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Para(Para),
    Table(Table),
}

impl Block {
    pub fn para(&self) -> Option<&Para> {
        match self {
            Block::Para(p) => Some(p),
            Block::Table(_) => None,
        }
    }

    pub fn para_mut(&mut self) -> Option<&mut Para> {
        match self {
            Block::Para(p) => Some(p),
            Block::Table(_) => None,
        }
    }

    /// Length for positions: characters, or 1 for a table (0 = before it, 1 = after it).
    pub fn len(&self) -> usize {
        match self {
            Block::Para(p) => p.len(),
            Block::Table(_) => 1,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TCell {
    /// Paragraphs (never empty, never a table).
    pub blocks: Vec<Block>,
}

impl Default for TCell {
    fn default() -> Self {
        TCell { blocks: vec![Block::Para(Para::default())] }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// Column widths in twips.
    pub widths: Vec<f32>,
    pub rows: Vec<Vec<TCell>>,
}

impl Table {
    pub fn new(rows: usize, cols: usize) -> Table {
        let cols = cols.max(1);
        Table { widths: vec![TEXT_TWIPS / cols as f32; cols], rows: (0..rows.max(1)).map(|_| (0..cols).map(|_| TCell::default()).collect()).collect() }
    }

    pub fn cols(&self) -> usize {
        self.widths.len()
    }

    /// Rectangular rows, a width per column, a paragraph in every cell.
    fn fix(&mut self) {
        if self.rows.is_empty() {
            self.rows.push(vec![TCell::default()]);
        }
        let n = self.rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
        for r in &mut self.rows {
            r.resize_with(n, TCell::default);
            for c in r.iter_mut() {
                c.blocks.retain(|b| matches!(b, Block::Para(_)));
                if c.blocks.is_empty() {
                    c.blocks.push(Block::Para(Para::default()));
                }
            }
        }
        if self.widths.len() != n {
            let known: Vec<f32> = self.widths.iter().copied().filter(|w| *w > 0.0).collect();
            let avg = if known.is_empty() { TEXT_TWIPS / n as f32 } else { known.iter().sum::<f32>() / known.len() as f32 };
            self.widths.resize(n, avg);
        }
        for w in &mut self.widths {
            // Also catches NaN.
            if (*w).partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
                *w = TEXT_TWIPS / n as f32;
            }
        }
    }

    fn paras_mut(&mut self) -> impl Iterator<Item = &mut Para> {
        self.rows.iter_mut().flatten().flat_map(|c| c.blocks.iter_mut()).filter_map(Block::para_mut)
    }

    fn paras(&self) -> impl Iterator<Item = &Para> {
        self.rows.iter().flatten().flat_map(|c| c.blocks.iter()).filter_map(Block::para)
    }
}

/// A table cell: the table's block index, row and column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct CellRef {
    pub table: usize,
    pub row: usize,
    pub col: usize,
}

/// A text position: the flow (the top level, or a table cell), the paragraph in
/// it and the character offset.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pos {
    pub cell: Option<CellRef>,
    pub para: usize,
    pub off: usize,
}

impl Pos {
    /// A position at the top level.
    pub fn new(para: usize, off: usize) -> Pos {
        Pos { cell: None, para, off }
    }

    pub fn in_cell(cell: CellRef, para: usize, off: usize) -> Pos {
        Pos { cell: Some(cell), para, off }
    }
}

/// An ordered range inside one flow. When a selection leaves a cell it is
/// lifted to the top level, where a table counts as one unit: (t, 0) is before
/// table t and (t, 1) after it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub flow: Option<CellRef>,
    pub a: (usize, usize),
    pub b: (usize, usize),
}

impl Span {
    pub fn is_empty(&self) -> bool {
        self.a == self.b
    }
    pub fn start(&self) -> Pos {
        Pos { cell: self.flow, para: self.a.0, off: self.a.1 }
    }
    pub fn end(&self) -> Pos {
        Pos { cell: self.flow, para: self.b.0, off: self.b.1 }
    }
}

/// What kind of change, for merging undo steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Typing,
    Deleting,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableOp {
    RowAbove,
    RowBelow,
    ColLeft,
    ColRight,
    DelRow,
    DelCol,
    DelTable,
}

struct Step {
    blocks: Vec<Block>,
    sel: (Pos, Pos),
}

const UNDO_LIMIT: usize = 200;

pub struct Doc {
    pub blocks: Vec<Block>,
    pub dirty: bool,
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The last change's kind and where it left the cursor (typing on from there merges).
    last: Option<(Edit, Pos)>,
    /// Goes up with every change (for caches such as search results).
    rev: u64,
}

impl Default for Doc {
    fn default() -> Self {
        Doc::new()
    }
}

/// Line break inside a paragraph, in text given to [`Doc::replace`].
pub const LINE_BREAK: char = '\u{2028}';

/// Lower case, one character for one (so offsets stay the same).
fn lower(c: char) -> char {
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

impl Doc {
    pub fn new() -> Doc {
        Doc::from_blocks(vec![Block::Para(Para::default())])
    }

    pub fn from_paras(paras: Vec<Para>) -> Doc {
        Doc::from_blocks(paras.into_iter().map(Block::Para).collect())
    }

    pub fn from_blocks(blocks: Vec<Block>) -> Doc {
        let mut d = Doc { blocks, dirty: false, undo: Vec::new(), redo: Vec::new(), last: None, rev: 0 };
        for b in &mut d.blocks {
            match b {
                Block::Para(p) => p.normalize(),
                Block::Table(t) => {
                    t.fix();
                    t.paras_mut().for_each(Para::normalize);
                }
            }
        }
        d.fix_structure();
        d
    }

    /// A paragraph after every table, and at the end.
    fn fix_structure(&mut self) {
        let mut i = 0;
        while i < self.blocks.len() {
            if matches!(self.blocks[i], Block::Table(_)) && !matches!(self.blocks.get(i + 1), Some(Block::Para(_))) {
                self.blocks.insert(i + 1, Block::Para(Para::default()));
            }
            i += 1;
        }
        if self.blocks.is_empty() {
            self.blocks.push(Block::Para(Para::default()));
        }
    }

    /// All top-level paragraphs (tables skipped) — handy for tests and simple documents.
    pub fn paras(&self) -> Vec<&Para> {
        self.blocks.iter().filter_map(Block::para).collect()
    }

    fn valid_cell(&self, c: CellRef) -> bool {
        matches!(self.blocks.get(c.table), Some(Block::Table(t)) if c.row < t.rows.len() && c.col < t.cols())
    }

    pub fn flow(&self, f: Option<CellRef>) -> &[Block] {
        match f {
            Some(c) if self.valid_cell(c) => match &self.blocks[c.table] {
                Block::Table(t) => &t.rows[c.row][c.col].blocks,
                Block::Para(_) => &self.blocks,
            },
            _ => &self.blocks,
        }
    }

    fn flow_mut(&mut self, f: Option<CellRef>) -> &mut Vec<Block> {
        match f {
            Some(c) if self.valid_cell(c) => match &mut self.blocks[c.table] {
                Block::Table(t) => &mut t.rows[c.row][c.col].blocks,
                Block::Para(_) => unreachable!("checked"),
            },
            _ => &mut self.blocks,
        }
    }

    pub fn table(&self, i: usize) -> Option<&Table> {
        match self.blocks.get(i) {
            Some(Block::Table(t)) => Some(t),
            _ => None,
        }
    }

    /// The paragraph a (clamped) position is in.
    pub fn para(&self, p: Pos) -> &Para {
        let p = self.clamp(p);
        self.flow(p.cell)[p.para].para().expect("clamped positions are in paragraphs")
    }

    /// A valid text position near `p` (a table position goes into its first cell).
    pub fn clamp(&self, p: Pos) -> Pos {
        let cell = p.cell.filter(|c| self.valid_cell(*c));
        let flow = self.flow(cell);
        let i = p.para.min(flow.len() - 1);
        match &flow[i] {
            Block::Para(q) => Pos { cell, para: i, off: p.off.min(q.len()) },
            Block::Table(_) => Pos::in_cell(CellRef { table: i, row: 0, col: 0 }, 0, 0),
        }
    }

    pub fn start(&self) -> Pos {
        self.clamp(Pos::default())
    }

    pub fn end(&self) -> Pos {
        self.clamp(Pos::new(self.blocks.len() - 1, usize::MAX))
    }

    pub fn fmt_at(&self, p: Pos) -> Fmt {
        let p = self.clamp(p);
        self.para(p).fmt_at(p.off)
    }

    /// Orders two positions into a range (see [`Span`]).
    pub fn span(&self, x: Pos, y: Pos) -> Span {
        let (x, y) = (self.clamp(x), self.clamp(y));
        if x.cell == y.cell {
            let (a, b) = ((x.para, x.off), (y.para, y.off));
            let (a, b) = if a <= b { (a, b) } else { (b, a) };
            return Span { flow: x.cell, a, b };
        }
        let (s, e) = if order_key(x) <= order_key(y) { (x, y) } else { (y, x) };
        let a = s.cell.map_or((s.para, s.off), |c| (c.table, 0));
        let b = e.cell.map_or((e.para, e.off), |c| (c.table, 1));
        Span { flow: None, a, b }
    }

    fn record(&mut self, kind: Edit, sel: (Pos, Pos)) {
        let merge = kind != Edit::Other && self.last.is_some_and(|(k, at)| k == kind && (at == sel.0 || at == sel.1));
        if !merge {
            self.undo.push(Step { blocks: self.blocks.clone(), sel });
            if self.undo.len() > UNDO_LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.dirty = true;
        self.rev += 1;
    }

    /// Changes with every edit, undo and redo.
    pub fn revision(&self) -> u64 {
        self.rev
    }

    /// Ends merging (the cursor moved, a button was pressed…).
    pub fn break_merge(&mut self) {
        self.last = None;
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Returns the selection to restore.
    pub fn undo(&mut self) -> Option<(Pos, Pos)> {
        let s = self.undo.pop()?;
        let now = std::mem::replace(&mut self.blocks, s.blocks);
        self.redo.push(Step { blocks: now, sel: s.sel });
        self.last = None;
        self.dirty = true;
        self.rev += 1;
        Some(s.sel)
    }

    pub fn redo(&mut self) -> Option<(Pos, Pos)> {
        let s = self.redo.pop()?;
        let now = std::mem::replace(&mut self.blocks, s.blocks);
        self.undo.push(Step { blocks: now, sel: s.sel });
        self.last = None;
        self.dirty = true;
        self.rev += 1;
        Some(s.sel)
    }

    /// The core edit, without undo: replaces `a..b` of a flow with `text`.
    fn replace_raw(&mut self, flow: Option<CellRef>, a: (usize, usize), b: (usize, usize), text: &str, fmt: &Fmt) -> (usize, usize) {
        let blocks = self.flow_mut(flow);
        let (ai, ao) = a;
        let (bi, bo) = b;
        // The end of the range: what joins the head, and the first block kept after it.
        let (mut tail, keep_from) = match &mut blocks[bi] {
            Block::Para(p) => {
                let k = p.cut(bo);
                (p.runs.split_off(k), bi + 1)
            }
            Block::Table(_) => (Vec::new(), if bo == 0 { bi } else { bi + 1 }),
        };
        // The start: the paragraph that receives the text (a new one next to a table).
        let head = if let Block::Para(p) = &mut blocks[ai] {
            let k = p.cut(ao);
            p.runs.truncate(k);
            if keep_from > ai + 1 {
                blocks.drain(ai + 1..keep_from);
            }
            ai
        } else {
            let at = if ao == 0 { ai } else { ai + 1 };
            if keep_from > at {
                blocks.drain(at..keep_from);
            }
            blocks.insert(at, Block::Para(Para { runs: Vec::new(), ..Para::default() }));
            at
        };
        // The head now ends where the text goes.
        let mut pos = (head, blocks[head].len());
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                let cur = blocks[pos.0].para().expect("head is a paragraph");
                let style = match cur.style {
                    PStyle::Title | PStyle::Heading(_) => PStyle::Normal,
                    s => s,
                };
                let next = Para { style, level: cur.level, align: cur.align, page_break: false, runs: Vec::new() };
                blocks.insert(pos.0 + 1, Block::Para(next));
                pos = (pos.0 + 1, 0);
            }
            let p = blocks[pos.0].para_mut().expect("paragraph");
            if !line.is_empty() {
                let line = line.replace(LINE_BREAK, "\n").replace(OBJ, "");
                if line.is_empty() {
                    continue;
                }
                pos.1 += line.chars().count();
                p.runs.push(Run::new(line, fmt.clone()));
            } else if p.runs.is_empty() {
                // Keep the typing format of an empty paragraph.
                p.runs.push(Run::new(String::new(), fmt.clone()));
            }
        }
        if tail.iter().all(|r| r.text.is_empty()) {
            tail.clear();
        }
        blocks[pos.0].para_mut().expect("paragraph").runs.append(&mut tail);
        for b in &mut blocks[head..=pos.0] {
            if let Block::Para(p) = b {
                p.normalize();
            }
        }
        if flow.is_none() {
            self.fix_structure();
        }
        pos
    }

    /// Replaces `x..y` with `text` in format `fmt`. In `text`, '\n' starts a new
    /// paragraph and [`LINE_BREAK`] is a line break. Returns the position after the text.
    pub fn replace(&mut self, x: Pos, y: Pos, text: &str, fmt: &Fmt, kind: Edit) -> Pos {
        let s = self.span(x, y);
        self.record(kind, (s.start(), s.end()));
        let (para, off) = self.replace_raw(s.flow, s.a, s.b, text, fmt);
        let p = Pos { cell: s.flow, para, off };
        self.last = Some((kind, p));
        p
    }

    /// Puts a picture over `x..y`; returns the position after it.
    pub fn insert_image(&mut self, x: Pos, y: Pos, img: Img) -> Pos {
        let f = self.fmt_at(self.span(x, y).start());
        let frag = [Block::Para(Para { runs: vec![Run::image(img, f)], ..Para::default() })];
        self.insert_blocks(x, y, &frag)
    }

    /// Ctrl+Enter: what follows the cursor starts a new page; returns the position there.
    pub fn page_break(&mut self, x: Pos, y: Pos) -> Pos {
        let s = self.span(x, y);
        self.record(Edit::Other, (s.start(), s.end()));
        let f = self.fmt_at(s.start());
        let (para, off) = self.replace_raw(s.flow, s.a, s.b, "\n", &f);
        if let Some(p) = self.flow_mut(s.flow)[para].para_mut() {
            p.page_break = true;
        }
        self.last = None;
        Pos { cell: s.flow, para, off }
    }

    pub fn delete(&mut self, x: Pos, y: Pos, kind: Edit) -> Pos {
        let s = self.span(x, y);
        let f = self.fmt_at(s.start());
        self.replace(x, y, "", &f, kind)
    }

    /// A copy of `x..y` (whole tables when the range spans them).
    pub fn slice(&self, x: Pos, y: Pos) -> Vec<Block> {
        let s = self.span(x, y);
        let blocks = self.flow(s.flow);
        let mut out = Vec::new();
        for (i, b) in blocks.iter().enumerate().take(s.b.0 + 1).skip(s.a.0) {
            match b {
                Block::Para(p) => {
                    let st = if i == s.a.0 { s.a.1 } else { 0 };
                    let en = if i == s.b.0 { s.b.1 } else { p.len() };
                    let mut q = p.clone();
                    q.runs = p.slice(st, en);
                    q.normalize();
                    out.push(Block::Para(q));
                }
                Block::Table(t) => {
                    let outside = (i == s.a.0 && s.a.1 == 1) || (i == s.b.0 && s.b.1 == 0);
                    if !outside {
                        out.push(Block::Table(t.clone()));
                    }
                }
            }
        }
        out
    }

    /// Pastes copied blocks over `x..y` (tables become plain paragraphs inside a cell).
    pub fn insert_blocks(&mut self, x: Pos, y: Pos, frag: &[Block]) -> Pos {
        let s = self.span(x, y);
        self.record(Edit::Other, (s.start(), s.end()));
        let f = self.fmt_at(s.start());
        let (pi, po) = self.replace_raw(s.flow, s.a, s.b, "", &f);
        let mut frag: Vec<Block> = if s.flow.is_some() {
            frag.iter()
                .flat_map(|b| match b {
                    Block::Para(p) => vec![Block::Para(p.clone())],
                    Block::Table(t) => t.paras().map(|p| Block::Para(p.clone())).collect(),
                })
                .collect()
        } else {
            frag.to_vec()
        };
        self.last = None;
        if frag.is_empty() {
            return Pos { cell: s.flow, para: pi, off: po };
        }
        let blocks = self.flow_mut(s.flow);
        let head = blocks[pi].para_mut().expect("paragraph");
        let k = head.cut(po);
        let tail = head.runs.split_off(k);
        let (style, level, align) = (head.style, head.level, head.align);
        if let Some(Block::Para(_)) = frag.first() {
            if let Block::Para(f0) = frag.remove(0) {
                head.runs.extend(f0.runs);
            }
        }
        if frag.is_empty() {
            let off = head.len();
            head.runs.extend(tail);
            head.normalize();
            return Pos { cell: s.flow, para: pi, off };
        }
        head.normalize();
        let mut last = match frag.last() {
            Some(Block::Para(_)) => match frag.pop() {
                Some(Block::Para(p)) => p,
                _ => unreachable!(),
            },
            _ => Para { style, level, align, page_break: false, runs: Vec::new() },
        };
        let off = last.len();
        last.runs.extend(tail);
        last.normalize();
        let n = frag.len();
        let at = pi + 1;
        blocks.splice(at..at, frag);
        blocks.insert(at + n, Block::Para(last));
        if s.flow.is_none() {
            self.fix_structure();
        }
        Pos { cell: s.flow, para: at + n, off }
    }

    /// Changes the character format of `x..y`.
    pub fn format(&mut self, x: Pos, y: Pos, f: impl Fn(&mut Fmt)) {
        let s = self.span(x, y);
        if s.is_empty() {
            return;
        }
        self.record(Edit::Other, (s.start(), s.end()));
        let blocks = self.flow_mut(s.flow);
        for (i, b) in blocks.iter_mut().enumerate().take(s.b.0 + 1).skip(s.a.0) {
            match b {
                Block::Para(p) => {
                    let start = if i == s.a.0 { s.a.1 } else { 0 };
                    let end = if i == s.b.0 { s.b.1 } else { p.len() };
                    let e = p.cut(end);
                    let before = p.runs.len();
                    let st = p.cut(start);
                    // Splitting at `start` shifts the end boundary by one.
                    let en = e + (p.runs.len() - before);
                    for r in &mut p.runs[st..en] {
                        f(&mut r.fmt);
                    }
                    p.normalize();
                }
                Block::Table(t) => {
                    let outside = (i == s.a.0 && s.a.1 == 1) || (i == s.b.0 && s.b.1 == 0);
                    if !outside {
                        for p in t.paras_mut() {
                            p.runs.iter_mut().for_each(|r| f(&mut r.fmt));
                            p.normalize();
                        }
                    }
                }
            }
        }
        self.last = None;
    }

    /// Changes the paragraphs touched by `x..y` (style, level, alignment).
    pub fn set_paras(&mut self, x: Pos, y: Pos, f: impl Fn(&mut Para)) {
        let s = self.span(x, y);
        self.record(Edit::Other, (s.start(), s.end()));
        let blocks = self.flow_mut(s.flow);
        for (i, b) in blocks.iter_mut().enumerate().take(s.b.0 + 1).skip(s.a.0) {
            match b {
                Block::Para(p) => f(p),
                Block::Table(t) => {
                    let outside = (i == s.a.0 && s.a.1 == 1) || (i == s.b.0 && s.b.1 == 0);
                    if !outside {
                        t.paras_mut().for_each(&f);
                    }
                }
            }
        }
        self.last = None;
    }

    /// Whether every character of `x..y` (or the typing position when empty) satisfies `f`.
    pub fn all_fmt(&self, x: Pos, y: Pos, f: impl Fn(&Fmt) -> bool) -> bool {
        let s = self.span(x, y);
        if s.is_empty() {
            return f(&self.fmt_at(s.start()));
        }
        self.slice(x, y).iter().all(|b| match b {
            Block::Para(p) => p.runs.iter().all(|r| r.text.is_empty() || f(&r.fmt)),
            Block::Table(t) => t.paras().all(|p| p.runs.iter().all(|r| r.text.is_empty() || f(&r.fmt))),
        })
    }

    /// Plain text of `x..y`; paragraphs separated by '\n', table cells by '\t'.
    pub fn text_range(&self, x: Pos, y: Pos) -> String {
        blocks_text(&self.slice(x, y))
    }

    /// Words and characters of the whole document, counted in place (no text is built).
    pub fn count_all(&self) -> (usize, usize) {
        let mut total = (0, 0);
        let mut add = |p: &Para| {
            let (w, c) = count_para(p);
            total.0 += w;
            total.1 += c;
        };
        for b in &self.blocks {
            match b {
                Block::Para(p) => add(p),
                Block::Table(t) => t.paras().for_each(&mut add),
            }
        }
        total
    }

    /// The whole text (for tests and word counts).
    pub fn plain_text(&self) -> String {
        blocks_text(&self.blocks)
    }

    /// The word around `p` (letters and digits), or the single character there.
    pub fn word_at(&self, p: Pos) -> (Pos, Pos) {
        let p = self.clamp(p);
        let chars: Vec<char> = self.para(p).text().chars().collect();
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let at = |off| Pos { off, ..p };
        let probe = if p.off < chars.len() && word(chars[p.off]) {
            p.off
        } else if p.off > 0 && word(chars[p.off - 1]) {
            p.off - 1
        } else {
            return (p, at((p.off + 1).min(chars.len())));
        };
        let mut s = probe;
        while s > 0 && word(chars[s - 1]) {
            s -= 1;
        }
        let mut e = probe;
        while e < chars.len() && word(chars[e]) {
            e += 1;
        }
        (at(s), at(e))
    }

    /// Ctrl+Left: the start of the previous word (across paragraphs).
    pub fn prev_word(&self, p: Pos) -> Pos {
        let p = self.clamp(p);
        if p.off == 0 {
            return self.next_para(p, false).unwrap_or(p);
        }
        let chars: Vec<char> = self.para(p).text().chars().collect();
        let mut i = p.off;
        while i > 0 && !chars[i - 1].is_alphanumeric() {
            i -= 1;
        }
        while i > 0 && chars[i - 1].is_alphanumeric() {
            i -= 1;
        }
        Pos { off: i, ..p }
    }

    /// Ctrl+Right: past the end of the next word.
    pub fn next_word(&self, p: Pos) -> Pos {
        let p = self.clamp(p);
        let chars: Vec<char> = self.para(p).text().chars().collect();
        if p.off >= chars.len() {
            return self.next_para(p, true).unwrap_or(p);
        }
        let mut i = p.off;
        while i < chars.len() && !chars[i].is_alphanumeric() {
            i += 1;
        }
        while i < chars.len() && chars[i].is_alphanumeric() {
            i += 1;
        }
        Pos { off: i, ..p }
    }

    /// One character left or right, into and out of table cells in reading order.
    pub fn step(&self, p: Pos, forward: bool) -> Pos {
        let p = self.clamp(p);
        let len = self.para(p).len();
        if forward && p.off < len {
            return Pos { off: p.off + 1, ..p };
        }
        if !forward && p.off > 0 {
            return Pos { off: p.off - 1, ..p };
        }
        self.next_para(p, forward).unwrap_or(p)
    }

    /// The start (forward) or end (backward) of the neighbouring paragraph in reading order.
    pub fn next_para(&self, p: Pos, forward: bool) -> Option<Pos> {
        let flow = self.flow(p.cell);
        if forward && p.para + 1 < flow.len() {
            return Some(self.enter(p.cell, p.para + 1, true));
        }
        if !forward && p.para > 0 {
            return Some(self.enter(p.cell, p.para - 1, false));
        }
        let c = p.cell?;
        let t = self.table(c.table)?;
        let cols = t.cols();
        let idx = c.row * cols + c.col;
        if forward {
            if idx + 1 < t.rows.len() * cols {
                let cell = CellRef { table: c.table, row: (idx + 1) / cols, col: (idx + 1) % cols };
                return Some(Pos::in_cell(cell, 0, 0));
            }
            (c.table + 1 < self.blocks.len()).then(|| self.enter(None, c.table + 1, true))
        } else {
            if idx > 0 {
                let cell = CellRef { table: c.table, row: (idx - 1) / cols, col: (idx - 1) % cols };
                let blocks = &t.rows[cell.row][cell.col].blocks;
                return Some(Pos::in_cell(cell, blocks.len() - 1, blocks[blocks.len() - 1].len()));
            }
            (c.table > 0).then(|| self.enter(None, c.table - 1, false))
        }
    }

    /// The start or end of block `i` of a flow (a table's first or last cell).
    fn enter(&self, cell: Option<CellRef>, i: usize, start: bool) -> Pos {
        match &self.flow(cell)[i] {
            Block::Para(q) => Pos { cell, para: i, off: if start { 0 } else { q.len() } },
            Block::Table(t) => {
                let (r, c) = if start { (0, 0) } else { (t.rows.len() - 1, t.cols() - 1) };
                let cell = CellRef { table: i, row: r, col: c };
                let blocks = &t.rows[r][c].blocks;
                if start {
                    Pos::in_cell(cell, 0, 0)
                } else {
                    Pos::in_cell(cell, blocks.len() - 1, blocks[blocks.len() - 1].len())
                }
            }
        }
    }

    /// The marker shown before each block of a flow: "•" for bullets, "1." for numbers.
    /// Numbering restarts after a non-list paragraph (or a table) and below a higher level.
    pub fn list_labels(&self, flow: Option<CellRef>) -> Vec<Option<String>> {
        list_labels(self.flow(flow))
    }

    // --- tables ---------------------------------------------------------------

    /// Inserts a rows × cols table at the cursor (top level only); returns its first cell.
    pub fn insert_table(&mut self, at: Pos, rows: usize, cols: usize) -> Option<Pos> {
        let at = self.clamp(at);
        if at.cell.is_some() {
            return None;
        }
        self.record(Edit::Other, (at, at));
        let i = at.para;
        let p = self.blocks[i].para().expect("paragraph");
        let (len, empty) = (p.len(), p.is_empty());
        let t = Block::Table(Table::new(rows, cols));
        let ti = if empty || at.off == 0 {
            self.blocks.insert(i, t);
            i
        } else if at.off >= len {
            self.blocks.insert(i + 1, t);
            i + 1
        } else {
            let f = self.fmt_at(at);
            self.replace_raw(None, (i, at.off), (i, at.off), "\n", &f);
            self.blocks.insert(i + 1, t);
            i + 1
        };
        self.fix_structure();
        self.last = None;
        Some(Pos::in_cell(CellRef { table: ti, row: 0, col: 0 }, 0, 0))
    }

    /// Adds or removes rows and columns; returns where the cursor goes.
    pub fn table_op(&mut self, at: Pos, op: TableOp) -> Pos {
        let at = self.clamp(at);
        let Some(c) = at.cell else { return at };
        self.record(Edit::Other, (at, at));
        self.last = None;
        let Block::Table(t) = &mut self.blocks[c.table] else { return at };
        let cols = t.cols();
        let new_row = || (0..cols).map(|_| TCell::default()).collect::<Vec<_>>();
        let mut cur = c;
        let mut remove = false;
        match op {
            TableOp::RowAbove => t.rows.insert(c.row, new_row()),
            TableOp::RowBelow => {
                t.rows.insert(c.row + 1, new_row());
                cur.row += 1;
            }
            TableOp::ColLeft | TableOp::ColRight => {
                let w = t.widths[c.col] / 2.0;
                t.widths[c.col] = w;
                let k = if op == TableOp::ColLeft { c.col } else { c.col + 1 };
                t.widths.insert(k, w);
                for r in &mut t.rows {
                    r.insert(k, TCell::default());
                }
                cur.col = k;
            }
            TableOp::DelRow if t.rows.len() > 1 => {
                t.rows.remove(c.row);
                cur.row = c.row.min(t.rows.len() - 1);
            }
            TableOp::DelCol if cols > 1 => {
                let w = t.widths.remove(c.col);
                // The width goes to the left neighbour (the right one for the first column).
                let nb = c.col.saturating_sub(1);
                t.widths[nb] += w;
                for r in &mut t.rows {
                    r.remove(c.col);
                }
                cur.col = nb;
            }
            _ => remove = true,
        }
        if remove {
            self.blocks.remove(c.table);
            self.fix_structure();
            return self.clamp(Pos::new(c.table, 0));
        }
        Pos::in_cell(cur, 0, 0)
    }

    /// Tab / Shift+Tab in a table: the neighbouring cell's whole text, selected
    /// (anchor, cursor). Tab in the last cell adds a row.
    pub fn next_cell(&mut self, at: Pos, back: bool) -> Option<(Pos, Pos)> {
        let c = self.clamp(at).cell?;
        let t = self.table(c.table)?;
        let cols = t.cols();
        let n = t.rows.len() * cols;
        let idx = c.row * cols + c.col;
        let to = if back {
            idx.checked_sub(1)?
        } else if idx + 1 < n {
            idx + 1
        } else {
            self.table_op(at, TableOp::RowBelow);
            n
        };
        let cell = CellRef { table: c.table, row: to / cols, col: to % cols };
        let blocks = self.flow(Some(cell));
        let last = blocks.len() - 1;
        Some((Pos::in_cell(cell, 0, 0), Pos::in_cell(cell, last, blocks[last].len())))
    }

    // --- find and replace -----------------------------------------------------

    /// Every match of `q` (ignoring case), in reading order. Matches stay within a paragraph.
    pub fn find_all(&self, q: &str) -> Vec<(Pos, Pos)> {
        let needle: Vec<char> = q.chars().map(lower).collect();
        let mut out = Vec::new();
        if needle.is_empty() {
            return out;
        }
        let mut search = |cell: Option<CellRef>, i: usize, p: &Para| {
            let hay: Vec<char> = p.text().chars().map(lower).collect();
            let mut k = 0;
            while k + needle.len() <= hay.len() {
                if hay[k..k + needle.len()] == needle[..] {
                    out.push((Pos { cell, para: i, off: k }, Pos { cell, para: i, off: k + needle.len() }));
                    k += needle.len();
                } else {
                    k += 1;
                }
            }
        };
        for (i, b) in self.blocks.iter().enumerate() {
            match b {
                Block::Para(p) => search(None, i, p),
                Block::Table(t) => {
                    for (r, row) in t.rows.iter().enumerate() {
                        for (c, cell) in row.iter().enumerate() {
                            let cr = CellRef { table: i, row: r, col: c };
                            for (j, b) in cell.blocks.iter().enumerate() {
                                if let Block::Para(p) = b {
                                    search(Some(cr), j, p);
                                }
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// Replaces the given matches (from [`Doc::find_all`]) with `with`, as one undo step.
    pub fn replace_matches(&mut self, matches: &[(Pos, Pos)], with: &str) -> usize {
        let Some(first) = matches.first() else { return 0 };
        self.record(Edit::Other, *first);
        let with = with.replace(['\n', '\r'], " ");
        for (a, b) in matches.iter().rev() {
            let f = self.fmt_at(Pos { off: a.off + 1, ..*a });
            self.replace_raw(a.cell, (a.para, a.off), (b.para, b.off), &with, &f);
        }
        self.last = None;
        matches.len()
    }
}

/// Sort key of a position in reading order.
pub fn order_key(p: Pos) -> (usize, usize, usize, usize, usize) {
    match p.cell {
        None => (p.para, 0, 0, 0, p.off),
        Some(c) => (c.table, c.row, c.col, p.para, p.off),
    }
}

fn list_labels(blocks: &[Block]) -> Vec<Option<String>> {
    let mut counters = [0u32; 9];
    let mut out = Vec::with_capacity(blocks.len());
    for b in blocks {
        let Block::Para(p) = b else {
            counters = [0; 9];
            out.push(None);
            continue;
        };
        let lvl = p.level.min(8) as usize;
        match p.style {
            PStyle::Number => {
                counters[lvl] += 1;
                for c in &mut counters[lvl + 1..] {
                    *c = 0;
                }
                out.push(Some(number_label(counters[lvl], lvl)));
            }
            PStyle::Bullet => {
                for c in &mut counters[lvl + 1..] {
                    *c = 0;
                }
                out.push(Some(["•", "◦", "▪"][lvl % 3].to_string()));
            }
            _ => {
                counters = [0; 9];
                out.push(None);
            }
        }
    }
    out
}

/// [`count`] for one paragraph, without building its text.
fn count_para(p: &Para) -> (usize, usize) {
    let (mut words, mut chars) = (0, 0);
    let (mut in_word, mut alnum) = (false, false);
    for c in p.runs.iter().flat_map(|r| r.text.chars()).filter(|c| *c != OBJ) {
        if c != '\n' {
            chars += 1;
        }
        if c.is_whitespace() {
            if in_word && alnum {
                words += 1;
            }
            in_word = false;
            alnum = false;
        } else {
            in_word = true;
            alnum |= c.is_alphanumeric();
        }
    }
    if in_word && alnum {
        words += 1;
    }
    (words, chars)
}

/// Words and characters (spaces included, paragraph breaks and pictures not) of a text.
pub fn count(text: &str) -> (usize, usize) {
    let words = text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count();
    let chars = text.chars().filter(|c| *c != '\n').count();
    (words, chars)
}

/// Plain text of blocks: paragraphs on lines, table cells separated by tabs.
pub fn blocks_text(blocks: &[Block]) -> String {
    let mut lines = Vec::new();
    for b in blocks {
        match b {
            Block::Para(p) => lines.push(p.text().replace(OBJ, "")),
            Block::Table(t) => {
                for row in &t.rows {
                    lines.push(row.iter().map(|c| c.blocks.iter().filter_map(Block::para).map(|p| p.text().replace(OBJ, "")).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join("\t"));
                }
            }
        }
    }
    lines.join("\n")
}

/// "1.", "a)", "i." by level, as Word's default multilevel list.
pub fn number_label(n: u32, level: usize) -> String {
    match level % 3 {
        0 => format!("{n}."),
        1 => format!("{})", alpha(n)),
        _ => format!("{}.", roman(n)),
    }
}

fn alpha(mut n: u32) -> String {
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push((b'a' + (n % 26) as u8) as char);
        n /= 26;
    }
    s.iter().rev().collect()
}

fn roman(mut n: u32) -> String {
    const T: [(u32, &str); 13] = [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")];
    let mut s = String::new();
    for (v, r) in T {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold() -> Fmt {
        Fmt { bold: true, ..Fmt::default() }
    }

    #[test]
    fn typing_paragraphs_and_undo_merging() {
        let mut d = Doc::new();
        let f = Fmt::default();
        let mut p = Pos::default();
        for c in ["Ár", "vízt", "űrő"] {
            p = d.replace(p, p, c, &f, Edit::Typing);
        }
        assert_eq!(p, Pos::new(0, 9));
        p = d.replace(p, p, "\n", &f, Edit::Typing);
        p = d.replace(p, p, "tükörfúrógép", &f, Edit::Typing);
        assert_eq!(d.plain_text(), "Árvíztűrő\ntükörfúrógép");
        assert_eq!(p, Pos::new(1, 12));
        assert_eq!(d.undo(), Some((Pos::default(), Pos::default())), "typing is one step");
        assert_eq!(d.plain_text(), "");
        d.redo();
        assert_eq!(d.plain_text(), "Árvíztűrő\ntükörfúrógép");
        // Deleting across the paragraph break joins them.
        let p = d.delete(Pos::new(0, 5), Pos::new(1, 5), Edit::Deleting);
        assert_eq!((d.plain_text().as_str(), p), ("Árvízfúrógép", Pos::new(0, 5)));
        d.undo();
        assert_eq!(d.blocks.len(), 2);
    }

    #[test]
    fn formatting_ranges_splits_and_merges_runs() {
        let mut d = Doc::from_paras(vec![Para::plain(PStyle::Normal, "egy kettő három")]);
        d.format(Pos::new(0, 4), Pos::new(0, 9), |f| f.bold = true);
        let r = &d.paras()[0].runs;
        assert_eq!(r.iter().map(|r| (r.text.as_str(), r.fmt.bold)).collect::<Vec<_>>(), vec![("egy ", false), ("kettő", true), (" három", false)]);
        assert!(d.all_fmt(Pos::new(0, 4), Pos::new(0, 9), |f| f.bold));
        assert!(!d.all_fmt(Pos::new(0, 3), Pos::new(0, 9), |f| f.bold));
        // Typing after the bold word continues bold; at the very start it is plain.
        assert!(d.fmt_at(Pos::new(0, 9)).bold);
        assert!(!d.fmt_at(Pos::new(0, 0)).bold);
        d.format(Pos::new(0, 0), Pos::new(0, 15), |f| f.bold = false);
        assert_eq!(d.paras()[0].runs.len(), 1, "same formats merge back");
        // Across paragraphs.
        let mut d = Doc::from_paras(vec![Para::plain(PStyle::Normal, "első"), Para::plain(PStyle::Normal, "második")]);
        d.format(Pos::new(0, 2), Pos::new(1, 3), |f| f.italic = true);
        assert_eq!(d.paras()[0].runs[1].text, "ső");
        assert_eq!(d.paras()[1].runs[0].text, "más");
        assert!(d.paras()[1].runs[0].fmt.italic && !d.paras()[1].runs[1].fmt.italic);
    }

    #[test]
    fn enter_after_heading_gives_normal_and_lists_continue() {
        let mut d = Doc::from_paras(vec![Para::plain(PStyle::Heading(1), "Bevezetés")]);
        let p = d.replace(Pos::new(0, 9), Pos::new(0, 9), "\nszöveg", &bold(), Edit::Typing);
        assert_eq!(d.paras()[1].style, PStyle::Normal);
        assert_eq!(p, Pos::new(1, 6));
        let mut d = Doc::from_paras(vec![Para::plain(PStyle::Number, "egy")]);
        d.replace(Pos::new(0, 3), Pos::new(0, 3), "\nkettő\nhárom", &Fmt::default(), Edit::Typing);
        assert!(d.paras().iter().all(|p| p.style == PStyle::Number));
        let mut sub = Para::plain(PStyle::Number, "a");
        sub.level = 1;
        d.blocks.insert(2, Block::Para(sub));
        d.blocks.push(Block::Para(Para::plain(PStyle::Normal, "x")));
        d.blocks.push(Block::Para(Para::plain(PStyle::Number, "újra")));
        let labels: Vec<_> = d.list_labels(None).into_iter().map(|l| l.unwrap_or_default()).collect();
        assert_eq!(labels, vec!["1.", "2.", "a)", "3.", "", "1."]);
        // A line break stays inside the paragraph.
        let mut d = Doc::new();
        d.replace(Pos::default(), Pos::default(), "a\u{2028}b", &Fmt::default(), Edit::Typing);
        assert_eq!((d.blocks.len(), d.paras()[0].text().as_str()), (1, "a\nb"));
    }

    #[test]
    fn empty_paragraph_keeps_its_typing_format() {
        let mut d = Doc::new();
        let p = d.replace(Pos::default(), Pos::default(), "Félkövér\n", &bold(), Edit::Typing);
        assert_eq!(p, Pos::new(1, 0));
        assert!(d.fmt_at(p).bold, "the new empty paragraph types bold");
        let q = d.replace(p, p, "tovább", &d.fmt_at(p), Edit::Typing);
        assert!(d.fmt_at(q).bold);
    }

    fn cell(table: usize, row: usize, col: usize) -> CellRef {
        CellRef { table, row, col }
    }

    #[test]
    fn tables_insert_navigate_and_edit() {
        let f = Fmt::default();
        let mut d = Doc::from_paras(vec![Para::plain(PStyle::Normal, "előtte"), Para::plain(PStyle::Normal, "utána")]);
        let p = d.insert_table(Pos::new(0, 6), 2, 2).unwrap();
        assert_eq!(p, Pos::in_cell(cell(1, 0, 0), 0, 0));
        assert!(matches!(d.blocks[1], Block::Table(_)) && d.blocks.len() == 3);
        let p = d.replace(p, p, "A1", &f, Edit::Typing);
        let (s, e) = d.next_cell(p, false).unwrap();
        assert_eq!(s.cell, Some(cell(1, 0, 1)));
        let p = d.replace(s, e, "B1", &f, Edit::Typing);
        // Reading order: end of B1 → A2 → … → after the table → back.
        assert_eq!(d.step(p, true), Pos::in_cell(cell(1, 1, 0), 0, 0));
        assert_eq!(d.step(Pos::in_cell(cell(1, 1, 1), 0, 0), true), Pos::new(2, 0));
        assert_eq!(d.step(Pos::new(2, 0), false), Pos::in_cell(cell(1, 1, 1), 0, 0));
        assert_eq!(d.step(Pos::in_cell(cell(1, 0, 0), 0, 0), false), Pos::new(0, 6));
        assert_eq!(d.plain_text(), "előtte\nA1\tB1\n\t\nutána");
        // Enter inside a cell adds a paragraph in the cell.
        let q = d.replace(Pos::in_cell(cell(1, 0, 0), 0, 2), Pos::in_cell(cell(1, 0, 0), 0, 2), "\nmásodik", &f, Edit::Typing);
        assert_eq!(q, Pos::in_cell(cell(1, 0, 0), 1, 7));
        assert_eq!(d.flow(Some(cell(1, 0, 0))).len(), 2);
        // Tab in the last cell adds a row.
        let (s, _) = d.next_cell(Pos::in_cell(cell(1, 1, 1), 0, 0), false).unwrap();
        assert_eq!(s.cell, Some(cell(1, 2, 0)));
        assert_eq!(d.table(1).unwrap().rows.len(), 3);
        // Columns: inserting halves the width, deleting gives it back.
        let w0 = d.table(1).unwrap().widths[0];
        let p = d.table_op(Pos::in_cell(cell(1, 0, 0), 0, 0), TableOp::ColRight);
        assert_eq!(p.cell, Some(cell(1, 0, 1)));
        assert_eq!(d.table(1).unwrap().widths[..2], [w0 / 2.0, w0 / 2.0]);
        d.table_op(p, TableOp::DelCol);
        assert_eq!(d.table(1).unwrap().widths[0], w0);
        // A selection leaving the table takes the whole table.
        let s = d.span(Pos::in_cell(cell(1, 0, 1), 0, 1), Pos::new(2, 2));
        assert_eq!((s.flow, s.a, s.b), (None, (1, 0), (2, 2)));
        let p = d.delete(Pos::new(0, 2), Pos::new(2, 2), Edit::Other);
        assert_eq!((d.plain_text().as_str(), p), ("elána", Pos::new(0, 2)));
        d.undo();
        assert_eq!(d.blocks.len(), 3);
        // Deleting the table leaves the cursor in the paragraph after it.
        let p = d.table_op(Pos::in_cell(cell(1, 0, 0), 0, 0), TableOp::DelTable);
        assert_eq!((d.blocks.len(), p), (2, Pos::new(1, 0)));
        // A table at the very end gets a paragraph after it.
        let mut d = Doc::new();
        d.insert_table(Pos::default(), 1, 1);
        assert!(matches!(d.blocks.as_slice(), [Block::Table(_), Block::Para(_)]));
    }

    #[test]
    fn find_and_replace_all_is_one_step() {
        let mut d = Doc::from_paras(vec![Para::plain(PStyle::Normal, "Alma, körte, ALMA"), Para::plain(PStyle::Normal, "almafa")]);
        let p = d.insert_table(Pos::new(1, 6), 1, 1).unwrap();
        d.replace(p, p, "zöld alma", &Fmt::default(), Edit::Typing);
        d.format(Pos::new(0, 0), Pos::new(0, 4), |f| f.bold = true);
        let m = d.find_all("alma");
        assert_eq!(m.len(), 4);
        assert_eq!(m[3].0, Pos::in_cell(cell(2, 0, 0), 0, 5));
        assert_eq!(d.replace_matches(&m, "szilva"), 4);
        assert_eq!(d.plain_text(), "szilva, körte, szilva\nszilvafa\nzöld szilva\n");
        assert!(d.fmt_at(Pos::new(0, 6)).bold, "a replacement takes the format of what it replaced");
        d.undo();
        assert_eq!(d.find_all("ALMA").len(), 4);
        assert!(d.find_all("").is_empty());
    }

    #[test]
    fn copy_and_paste_blocks_keeps_formatting() {
        let mut d = Doc::from_paras(vec![Para::plain(PStyle::Heading(1), "Cím"), Para::plain(PStyle::Normal, "félkövér szó"), Para::plain(PStyle::Normal, "vége")]);
        d.format(Pos::new(1, 0), Pos::new(1, 8), |f| f.bold = true);
        let frag = d.slice(Pos::new(0, 1), Pos::new(1, 8));
        assert_eq!(blocks_text(&frag), "ím\nfélkövér");
        let p = d.insert_blocks(Pos::new(2, 4), Pos::new(2, 4), &frag);
        assert_eq!(d.plain_text(), "Cím\nfélkövér szó\nvégeím\nfélkövér");
        assert_eq!(p, Pos::new(3, 8));
        assert!(d.paras()[3].runs[0].fmt.bold);
        // Inside a single paragraph the pasted runs join it.
        let frag = d.slice(Pos::new(1, 0), Pos::new(1, 3));
        let p = d.insert_blocks(Pos::new(2, 0), Pos::new(2, 0), &frag);
        assert_eq!((d.paras()[2].text().as_str(), p), ("félvégeím", Pos::new(2, 3)));
        // A table pasted into a cell becomes paragraphs.
        let t = d.insert_table(Pos::new(0, 3), 1, 2).unwrap();
        let q = d.replace(t, t, "x", &Fmt::default(), Edit::Typing);
        let frag = d.slice(Pos::new(0, 0), Pos::new(2, 0));
        assert!(frag.iter().any(|b| matches!(b, Block::Table(_))));
        let r = d.insert_blocks(q, q, &frag);
        assert_eq!(r.cell, q.cell);
        assert!(d.flow(q.cell).iter().all(|b| matches!(b, Block::Para(_))));
    }

    #[test]
    fn counting_in_place_matches_counting_the_text() {
        let mut d = Doc::from_paras(vec![Para::plain(PStyle::Normal, "Egy, kettő –  három!\tnégy"), Para::plain(PStyle::Normal, "öt"), Para::default()]);
        d.format(Pos::new(0, 1), Pos::new(0, 6), |f| f.bold = true);
        let t = d.insert_table(Pos::new(1, 2), 1, 2).unwrap();
        d.replace(t, t, "cella szó", &Fmt::default(), Edit::Typing);
        // "–" alone is not a word; a word may span runs (the bold "gy, k").
        assert_eq!(d.count_all(), (7, 36));
        assert_eq!(d.count_all().0, count(&d.plain_text()).0);
    }

    #[test]
    fn words_and_text_ranges() {
        let d = Doc::from_paras(vec![Para::plain(PStyle::Normal, "Hello, világ!"), Para::plain(PStyle::Normal, "második sor")]);
        assert_eq!(d.word_at(Pos::new(0, 9)), (Pos::new(0, 7), Pos::new(0, 12)));
        assert_eq!(d.next_word(Pos::new(0, 0)), Pos::new(0, 5));
        assert_eq!(d.next_word(Pos::new(0, 5)), Pos::new(0, 12));
        assert_eq!(d.next_word(Pos::new(0, 13)), Pos::new(1, 0));
        assert_eq!(d.prev_word(Pos::new(0, 12)), Pos::new(0, 7));
        assert_eq!(d.prev_word(Pos::new(1, 0)), Pos::new(0, 13));
        assert_eq!(d.text_range(Pos::new(0, 7), Pos::new(1, 7)), "világ!\nmásodik");
        assert_eq!(number_label(4, 2), "iv.");
        assert_eq!(number_label(28, 1), "ab)");
    }
}
