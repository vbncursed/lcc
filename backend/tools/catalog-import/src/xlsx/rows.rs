//! Row streaming: the cell state machine behind [`Workbook::sheet_rows`].

use quick_xml::events::{BytesStart, Event};

use super::entry::{XmlReader, attr, expect_closed, next_event, resolve_ref};
use super::{Cell, CellKind, SharedFormula, XlsxError, split_a1};
use crate::shared_formulas::MasterTexts;

/// Streaming row iterator; see [`Workbook::sheet_rows`].
pub struct Rows<'a> {
    pub(super) reader: XmlReader,
    pub(super) buf: Vec<u8>,
    pub(super) parser: CellParser<'a>,
    pub(super) done: bool,
    /// `</worksheet>` was seen; end of input before it is a truncated part.
    pub(super) closed: bool,
}

impl Iterator for Rows<'_> {
    type Item = Result<Vec<Cell>, XlsxError>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        match self.advance() {
            Ok(Some(row)) => Some(Ok(row)),
            Ok(None) => {
                self.done = true;
                None
            }
            Err(e) => {
                self.done = true;
                Some(Err(e))
            }
        }
    }
}

impl Rows<'_> {
    fn advance(&mut self) -> Result<Option<Vec<Cell>>, XlsxError> {
        let mut cells = Vec::new();
        loop {
            let ev = next_event(&mut self.reader, &mut self.buf)?;
            if self.parser.feed_text(&ev)? {
                continue;
            }
            if matches!(ev, Event::Eof) {
                return expect_closed(self.closed, "worksheet").map(|()| None);
            }
            if on_event(&mut self.parser, &mut self.closed, ev, &mut cells)? {
                return Ok(Some(cells));
            }
        }
    }
}

/// Feeds one event to the cell parser; true when `cells` hold a complete row.
fn on_event(
    parser: &mut CellParser<'_>,
    closed: &mut bool,
    ev: Event<'_>,
    cells: &mut Vec<Cell>,
) -> Result<bool, XlsxError> {
    match ev {
        Event::Start(e) => parser.start(&e, false)?,
        Event::Empty(e) => {
            parser.start(&e, true)?;
            cells.extend(parser.take_empty_styled());
        }
        Event::End(e) => return on_end(parser, closed, e.local_name().as_ref(), cells),
        _ => {}
    }
    Ok(false)
}

/// A closing tag: `</row>` completes the row if it has cells.
fn on_end(
    parser: &mut CellParser<'_>,
    closed: &mut bool,
    name: &str,
    cells: &mut Vec<Cell>,
) -> Result<bool, XlsxError> {
    match name {
        "row" => return Ok(!cells.is_empty()),
        "worksheet" => *closed = true,
        name => cells.extend(parser.end(name)?),
    }
    Ok(false)
}

/// The `s` attribute of the cell `r`, if it has one.
fn cell_style(e: &BytesStart<'_>, r: &str) -> Result<Option<u32>, XlsxError> {
    let Some(v) = attr(e, "s")? else {
        return Ok(None);
    };
    v.parse().map(Some).map_err(|_| XlsxError::BadCellStyle {
        cell: r.to_owned(),
        value: v,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Target {
    None,
    V,
    F,
    InlineT,
}

#[derive(Default)]
struct Pending {
    col: String,
    row: u32,
    ty: String,
    style: Option<u32>,
    v: String,
    inline: String,
    formula: String,
    has_formula: bool,
    f_shared: bool,
    f_si: Option<String>,
    f_ref: Option<String>,
    f_master: bool,
}

/// Which cells without a value are still yielded.
#[derive(Default)]
pub(super) struct Keep {
    /// Empty cells that carry a style.
    pub styled_empty: bool,
    /// Formula cells without a cached value.
    pub empty_formulas: bool,
}

/// Event-driven cell state machine, independent of the XML reader so that it
/// can hold borrows of its own fields only.
pub(super) struct CellParser<'a> {
    shared: &'a [String],
    masters: MasterTexts,
    cur: Option<Pending>,
    row_hidden: bool,
    target: Target,
    in_phonetic: bool,
    pub keep: Keep,
    empty_styled: Option<Cell>,
}

impl<'a> CellParser<'a> {
    pub fn new(shared: &'a [String]) -> Self {
        Self {
            shared,
            masters: MasterTexts::default(),
            cur: None,
            row_hidden: false,
            target: Target::None,
            in_phonetic: false,
            keep: Keep::default(),
            empty_styled: None,
        }
    }

    /// The styled empty cell produced by the last `<c .../>` tag, if kept.
    fn take_empty_styled(&mut self) -> Option<Cell> {
        self.empty_styled.take()
    }

    fn styled_empty(&self, col: String, row: u32, style: Option<u32>) -> Cell {
        Cell {
            col,
            row,
            value: String::new(),
            kind: CellKind::Number,
            formula: None,
            shared: None,
            style,
            row_hidden: self.row_hidden,
        }
    }

    /// Character data goes to the open `<v>`/`<f>`/`<t>`; true if `ev` was some.
    fn feed_text(&mut self, ev: &Event<'_>) -> Result<bool, XlsxError> {
        match ev {
            Event::Text(t) => self.text(&t.xml10_content()),
            Event::CData(t) => self.text(&t.xml10_content()),
            Event::GeneralRef(r) => self.text(&resolve_ref(r)?),
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn start(&mut self, e: &BytesStart<'_>, empty: bool) -> Result<(), XlsxError> {
        let name = e.local_name();
        match name.as_ref() {
            "row" => {
                self.row_hidden = matches!(attr(e, "hidden")?.as_deref(), Some("1" | "true"));
            }
            "c" => self.start_cell(e, empty)?,
            "f" => self.start_formula(e, empty)?,
            name if !empty => self.start_text(name),
            _ => {}
        }
        Ok(())
    }

    /// An open (not self-closing) element whose text matters.
    fn start_text(&mut self, name: &str) {
        match name {
            "v" => self.target = Target::V,
            "rPh" => self.in_phonetic = true,
            "t" if self.cur.is_some() && !self.in_phonetic => self.target = Target::InlineT,
            _ => {}
        }
    }

    /// `<c>`: opens a cell, or for an empty one keeps a styled empty cell.
    fn start_cell(&mut self, e: &BytesStart<'_>, empty: bool) -> Result<(), XlsxError> {
        // An empty `<c/>` only matters as a styled empty cell; skip the
        // attribute parsing and allocation otherwise (hot on large sheets).
        if empty && !self.keep.styled_empty {
            return Ok(());
        }
        let r = attr(e, "r")?.unwrap_or_default();
        let (col, _, row) = split_a1(&r).ok_or_else(|| XlsxError::BadCellRef(r.clone()))?;
        let style = cell_style(e, &r)?;
        let pending = Pending {
            col: col.to_owned(),
            row,
            ty: attr(e, "t")?.unwrap_or_default(),
            style,
            ..Pending::default()
        };
        if !empty {
            self.cur = Some(pending);
        } else if pending.style.is_some() {
            self.empty_styled = Some(self.styled_empty(pending.col, pending.row, pending.style));
        }
        Ok(())
    }

    /// `<f>` inside a cell: remembers its attributes; an empty one is complete.
    fn start_formula(&mut self, e: &BytesStart<'_>, empty: bool) -> Result<(), XlsxError> {
        let Some(p) = &mut self.cur else {
            return Ok(());
        };
        p.has_formula = true;
        p.f_shared = attr(e, "t")?.as_deref() == Some("shared");
        p.f_si = attr(e, "si")?;
        p.f_ref = attr(e, "ref")?;
        if empty {
            self.finish_formula();
        } else {
            self.target = Target::F;
        }
        Ok(())
    }

    fn text(&mut self, s: &str) {
        let Some(p) = &mut self.cur else { return };
        match self.target {
            Target::V => p.v.push_str(s),
            Target::F => p.formula.push_str(s),
            Target::InlineT if !self.in_phonetic => p.inline.push_str(s),
            _ => {}
        }
    }

    fn finish_formula(&mut self) {
        let Some(p) = &mut self.cur else { return };
        if p.f_shared
            && let Some(si) = &p.f_si
        {
            p.f_master = !p.formula.is_empty();
            p.formula = self.masters.resolve(si, &p.formula);
        }
    }

    fn end(&mut self, name: &str) -> Result<Option<Cell>, XlsxError> {
        match name {
            "v" | "t" => self.target = Target::None,
            "f" => {
                self.target = Target::None;
                self.finish_formula();
            }
            "rPh" => self.in_phonetic = false,
            "c" => return self.cur.take().map_or(Ok(None), |p| self.finish_cell(p)),
            _ => {}
        }
        Ok(None)
    }

    /// The text of a finished cell: shared string, inline string or `<v>`.
    fn cell_value(&self, p: &mut Pending) -> Result<String, XlsxError> {
        match p.ty.as_str() {
            "s" if p.v.trim().is_empty() => Ok(String::new()),
            "s" => {
                p.v.trim()
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| self.shared.get(i))
                    .cloned()
                    .ok_or_else(|| XlsxError::BadSharedString {
                        cell: format!("{}{}", p.col, p.row),
                    })
            }
            "inlineStr" => Ok(std::mem::take(&mut p.inline)),
            _ => Ok(std::mem::take(&mut p.v)),
        }
    }

    /// The cell of a finished `<c>`; `None` if it holds nothing worth yielding.
    fn finish_cell(&mut self, mut p: Pending) -> Result<Option<Cell>, XlsxError> {
        let value = self.cell_value(&mut p)?;
        let has_formula = p.has_formula;
        if value.is_empty() && !(self.keep.empty_formulas && has_formula) {
            return Ok((self.keep.styled_empty && p.style.is_some())
                .then(|| self.styled_empty(p.col, p.row, p.style)));
        }
        let shared = match (p.f_shared, p.f_si) {
            (true, Some(si)) => Some(SharedFormula {
                si,
                master: p.f_master,
                range: p.f_ref,
            }),
            _ => None,
        };
        Ok(Some(Cell {
            kind: kind_of(&p.ty),
            col: p.col,
            row: p.row,
            value,
            formula: (has_formula && !p.formula.is_empty()).then_some(p.formula),
            shared,
            style: p.style,
            row_hidden: self.row_hidden,
        }))
    }
}

/// The value type of a cell from its `t` attribute.
fn kind_of(ty: &str) -> CellKind {
    match ty {
        "s" | "str" | "inlineStr" | "d" => CellKind::Text,
        "b" => CellKind::Bool,
        "e" => CellKind::Error,
        _ => CellKind::Number,
    }
}
