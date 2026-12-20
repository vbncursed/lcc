//! A sheet's cells with merges resolved, and the blocks read from them.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::{Map, Value, json};

use super::{Group, HEADER_FILL, MatrixError, REGIONS_HEADER_ROWS};
use crate::xlsx::{MergeRange, Workbook};
use xlcalc::addr::col_to_index;

type Pos = (u32, u32);

struct Slot {
    addr: String,
    text: String,
    style: Option<u32>,
}

/// A sheet's cells with merges resolved: only anchors carry text; covered cells are dropped.
pub(super) struct Grid<'a> {
    wb: &'a Workbook,
    slots: HashMap<Pos, Slot>,
    anchors: HashMap<Pos, MergeRange>,
    /// Non-blank, uncovered cells in row-major order (computed once).
    text: Vec<Pos>,
    /// Number of those cells per row.
    per_row: HashMap<u32, usize>,
}

fn read_slots(wb: &Workbook, name: &str) -> Result<HashMap<Pos, Slot>, MatrixError> {
    let mut slots = HashMap::new();
    for row in wb.sheet_rows_styled(name)? {
        for c in row? {
            let Some(col) = col_to_index(&c.col) else {
                continue;
            };
            let pos = (c.row, col);
            let addr = c.reference();
            slots.insert(
                pos,
                Slot {
                    addr,
                    text: c.value,
                    style: c.style,
                },
            );
        }
    }
    Ok(slots)
}
impl<'a> Grid<'a> {
    pub(super) fn read(wb: &'a Workbook, name: &str) -> Result<Self, MatrixError> {
        let slots = read_slots(wb, name)?;
        // shortcut: a merge is clamped to the used extent of the sheet (cells past it
        // do not exist), so `A1:XFD1048576` costs nothing; upgrade if spans must outlive it.
        let extent = slots
            .keys()
            .fold((0, 0), |e, p| (e.0.max(p.0), e.1.max(p.1)));
        let anchors = wb
            .merged_ranges(name)?
            .into_iter()
            .map(|m| MergeRange {
                last_row: m.last_row.min(extent.0.max(m.first_row)),
                last_col: m.last_col.min(extent.1.max(m.first_col)),
                ..m
            })
            .map(|m| ((m.first_row, m.first_col), m))
            .collect();
        let mut grid = Self {
            wb,
            slots,
            anchors,
            text: Vec::new(),
            per_row: HashMap::new(),
        };
        grid.text = grid.text_cells();
        for p in &grid.text {
            *grid.per_row.entry(p.0).or_default() += 1;
        }
        Ok(grid)
    }

    /// Inside a merge but not its anchor.
    fn is_covered(&self, pos: Pos) -> bool {
        self.anchors.iter().any(|(&anchor, m)| {
            anchor != pos
                && (m.first_row..=m.last_row).contains(&pos.0)
                && (m.first_col..=m.last_col).contains(&pos.1)
        })
    }

    pub(super) fn text_at(&self, pos: Pos) -> &str {
        self.slots.get(&pos).map_or("", |s| s.text.as_str())
    }

    /// Addresses of non-blank cells hidden under a merge (their text is not read).
    pub(super) fn covered_text(&self) -> Vec<String> {
        let mut v: Vec<(Pos, &str)> = self
            .slots
            .iter()
            .filter(|(p, s)| self.is_covered(**p) && !s.text.trim().is_empty())
            .map(|(p, s)| (*p, s.addr.as_str()))
            .collect();
        v.sort_unstable();
        v.into_iter().map(|(_, a)| a.to_owned()).collect()
    }

    /// Non-blank, uncovered cells in row-major order.
    fn text_cells(&self) -> Vec<Pos> {
        let mut v: Vec<Pos> = self
            .slots
            .iter()
            .filter(|(p, s)| !self.is_covered(**p) && !s.text.trim().is_empty())
            .map(|(p, _)| *p)
            .collect();
        v.sort_unstable();
        v
    }

    pub(super) fn first_text_col(&self, row: u32) -> u32 {
        self.text.iter().find(|p| p.0 == row).map_or(1, |p| p.1)
    }

    /// (last row, last col) of the cell, following its merge.
    pub(super) fn span_of(&self, pos: Pos) -> Pos {
        self.anchors
            .get(&pos)
            .map_or(pos, |m| (m.last_row, m.last_col))
    }

    /// Rows holding text or covered by a merge whose anchor holds text.
    pub(super) fn filled_rows(&self) -> BTreeSet<u32> {
        let mut rows = BTreeSet::new();
        for &p in &self.text {
            rows.extend(p.0..=self.span_of(p).0);
        }
        rows
    }

    pub(super) fn groups<'r>(&self, rows: impl Iterator<Item = &'r u32>) -> Vec<Group> {
        let mut notes = self.note_rows();
        notes.extend(self.title_rows());
        let mut out: Vec<Group> = Vec::new();
        for &r in rows {
            let apart = notes.contains(&r) || notes.contains(&(r - 1));
            match out.last_mut() {
                Some(g) if g.rows.last() == Some(&(r - 1)) && !apart => g.rows.push(r),
                _ => out.push(Group {
                    rows: vec![r],
                    cols: (u32::MAX, 0),
                    single: None,
                }),
            }
        }
        self.measure(&mut out);
        out
    }

    /// Column extent of every group, and the text of one that holds a single cell.
    fn measure(&self, groups: &mut [Group]) {
        let group_of: HashMap<u32, usize> = groups
            .iter()
            .enumerate()
            .flat_map(|(i, g)| g.rows.iter().map(move |&r| (r, i)))
            .collect();
        for &p in &self.text {
            if let Some(&i) = group_of.get(&p.0) {
                let g = &mut groups[i];
                g.cols = (g.cols.0.min(p.1), g.cols.1.max(self.span_of(p).1));
            }
        }
        for g in groups {
            let mut own = self.text.iter().filter(|p| g.rows.contains(&p.0));
            if let (Some(only), None) = (own.next(), own.next()) {
                g.single = Some(self.text_at(*only).trim().to_owned());
            }
        }
    }

    /// A lone label right above a header row names the table below it, unless
    /// it is itself a header row (the first of two).
    fn title_rows(&self) -> HashSet<u32> {
        let header_at = |r: u32| {
            self.slots
                .keys()
                .any(|&p| p.0 == r && self.fill_key(p).as_deref() == Some(HEADER_FILL))
        };
        self.per_row
            .iter()
            .filter(|&(&r, &n)| n == 1 && !header_at(r) && header_at(r + 1))
            .map(|(&r, _)| r)
            .collect()
    }

    /// Rows made of one `*` cell (a footnote), even right under a table.
    fn note_rows(&self) -> HashSet<u32> {
        let covered_in = |row: u32| -> usize {
            self.anchors
                .iter()
                .filter(|(_, m)| (m.first_row..=m.last_row).contains(&row))
                .map(|(&(anchor_row, _), m)| {
                    let width = (m.last_col - m.first_col + 1) as usize;
                    width - usize::from(anchor_row == row)
                })
                .sum()
        };
        self.text
            .iter()
            .filter(|&&p| {
                let (last_row, last_col) = self.span_of(p);
                self.per_row[&p.0] == 1
                    && self.text_at(p).trim_start().starts_with('*')
                    && last_row == p.0
                    && covered_in(p.0) == (last_col - p.1) as usize
            })
            .map(|p| p.0)
            .collect()
    }

    pub(super) fn block(&self, g: &Group, regions: bool) -> Result<Value, MatrixError> {
        if let Some(text) = &g.single {
            let kind = if text.starts_with('*') {
                "note"
            } else {
                "heading"
            };
            return Ok(json!({ "kind": kind, "text": text }));
        }
        let header_rows = if regions {
            REGIONS_HEADER_ROWS
        } else {
            g.rows
                .iter()
                .take_while(|&&r| self.is_header_row(r, g.cols))
                .count()
        };
        let rows = g
            .rows
            .iter()
            .enumerate()
            .map(|(i, &r)| self.row(r, g.cols, regions && i >= header_rows))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(json!({ "kind": "table", "header_rows": header_rows, "rows": rows }))
    }

    fn is_header_row(&self, row: u32, cols: (u32, u32)) -> bool {
        (cols.0..=cols.1).any(|c| self.fill_key((row, c)).as_deref() == Some(HEADER_FILL))
    }

    fn fill_key(&self, pos: Pos) -> Option<String> {
        self.wb.fill_key(self.slots.get(&pos)?.style?)
    }

    fn row(&self, row: u32, cols: (u32, u32), toned: bool) -> Result<Vec<Value>, MatrixError> {
        (cols.0..=cols.1)
            .map(|c| (row, c))
            .filter(|&p| !self.is_covered(p))
            .map(|p| self.cell(p, toned))
            .collect()
    }

    fn cell(&self, pos: Pos, toned: bool) -> Result<Value, MatrixError> {
        let mut cell = Map::new();
        let text = self.text_at(pos);
        cell.insert(
            "text".into(),
            if text.trim().is_empty() { "" } else { text }.into(),
        );
        if let Some(m) = self.anchors.get(&pos) {
            for (key, n) in [
                ("colspan", m.last_col - m.first_col + 1),
                ("rowspan", m.last_row - m.first_row + 1),
            ]
            .into_iter()
            .filter(|&(_, n)| n > 1)
            {
                cell.insert(key.into(), n.into());
            }
        }
        if let Some(tone) = self.tone(pos, toned)? {
            cell.insert("tone".into(), tone.into());
        }
        Ok(Value::Object(cell))
    }

    fn tone(&self, pos: Pos, toned: bool) -> Result<Option<&'static str>, MatrixError> {
        if !toned {
            return Ok(None);
        }
        let unknown = |fill: String| MatrixError::UnknownFill {
            cell: self
                .slots
                .get(&pos)
                .map_or_else(String::new, |s| s.addr.clone()),
            fill,
        };
        if let Some(style) = self.slots.get(&pos).and_then(|s| s.style)
            && !self.wb.has_style(style)
        {
            return Err(unknown(format!("style:{style}")));
        }
        let Some(fill) = self.fill_key(pos) else {
            return Ok(None);
        };
        match fill.as_str() {
            "FF92D050" => Ok(Some("good")),
            "FFFFFF00" => Ok(Some("conditional")),
            "theme:0:-0.15" => Ok(Some("bad")),
            _ => Err(unknown(fill)),
        }
    }
}
