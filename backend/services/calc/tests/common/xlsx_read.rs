//! Minimal independent reader of a produced package, for the tests.
#![allow(dead_code, clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::io::Read;

use quick_xml::{Reader, events::Event};

pub type Parts = BTreeMap<String, Vec<u8>>;

pub fn read_package(bytes: &[u8]) -> Parts {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    let mut parts = Parts::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        parts.insert(file.name().unwrap().into_owned(), data);
    }
    parts
}

#[derive(Debug, Default, Clone)]
pub struct Cell {
    pub style: Option<String>,
    pub t: Option<String>,
    pub formula: Option<String>,
    pub v: Option<String>,
    pub inline: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Empty,
    Num(f64),
    Text(String),
    Bool(bool),
    Error(String),
}

impl Cell {
    pub fn value(&self, sst: &[String]) -> Val {
        match self.t.as_deref() {
            Some("inlineStr") => Val::Text(self.inline.clone().unwrap_or_default()),
            Some("s") => Val::Text(sst[self.v.as_ref().unwrap().parse::<usize>().unwrap()].clone()),
            Some("str") => Val::Text(self.v.clone().unwrap_or_default()),
            Some("b") => Val::Bool(self.v.as_deref() == Some("1")),
            Some("e") => Val::Error(self.v.clone().unwrap_or_default()),
            _ => match self.v.as_deref() {
                None | Some("") => Val::Empty,
                Some(v) => Val::Num(v.parse().unwrap()),
            },
        }
    }
}

pub fn shared_strings(parts: &Parts) -> Vec<String> {
    let Some(xml) = parts.get("xl/sharedStrings.xml") else {
        return Vec::new();
    };
    let mut reader = Reader::from_reader(xml.as_slice());
    let (mut out, mut cur, mut in_t) = (Vec::new(), String::new(), false);
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) if e.name().as_ref() == "t" => in_t = true,
            Event::End(e) if e.name().as_ref() == "t" => in_t = false,
            Event::End(e) if e.name().as_ref() == "si" => out.push(std::mem::take(&mut cur)),
            Event::Text(t) if in_t => cur.push_str(&t.xml10_content()),
            Event::GeneralRef(r) if in_t => cur.push_str(&resolve_ref(&r.xml10_content())),
            Event::Eof => break,
            _ => {}
        }
    }
    out
}

fn resolve_ref(name: &str) -> String {
    match name {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        other => format!("&{other};"),
    }
}

fn open_cell(e: &quick_xml::events::BytesStart<'_>) -> (String, Cell) {
    let mut cell = Cell::default();
    let mut addr = String::new();
    for a in e.attributes() {
        let a = a.unwrap();
        let val = a
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .unwrap()
            .into_owned();
        match a.key.as_ref() {
            "r" => addr = val,
            "s" => cell.style = Some(val),
            "t" => cell.t = Some(val),
            _ => {}
        }
    }
    (addr, cell)
}

/// All cells of a sheet part by address.
pub fn cells(parts: &Parts, path: &str) -> BTreeMap<String, Cell> {
    let mut reader = Reader::from_reader(parts[path].as_slice());
    let mut out = BTreeMap::new();
    let mut open: Option<(String, Cell)> = None;
    let mut field: Option<&str> = None;
    loop {
        match reader.read_event().unwrap() {
            Event::Empty(e) if e.name().as_ref() == "c" => {
                let (addr, cell) = open_cell(&e);
                out.insert(addr, cell);
            }
            Event::Start(e) if e.name().as_ref() == "c" => open = Some(open_cell(&e)),
            Event::Start(e) => {
                if let Some((_, cell)) = open.as_mut() {
                    match e.name().as_ref() {
                        "f" => {
                            field = Some("f");
                            cell.formula.get_or_insert_with(String::new);
                        }
                        "v" => {
                            field = Some("v");
                            cell.v.get_or_insert_with(String::new);
                        }
                        "t" => {
                            field = Some("is");
                            cell.inline.get_or_insert_with(String::new);
                        }
                        _ => {}
                    }
                }
            }
            ev @ (Event::Text(_) | Event::GeneralRef(_)) => {
                let s = match ev {
                    Event::Text(t) => t.xml10_content().into_owned(),
                    Event::GeneralRef(r) => resolve_ref(&r.xml10_content()),
                    _ => unreachable!(),
                };
                if let Some((_, cell)) = open.as_mut() {
                    match field {
                        Some("f") => cell.formula.as_mut().unwrap().push_str(&s),
                        Some("v") => cell.v.as_mut().unwrap().push_str(&s),
                        Some("is") => cell.inline.as_mut().unwrap().push_str(&s),
                        _ => {}
                    }
                }
            }
            Event::End(e) => match e.name().as_ref() {
                "f" | "v" | "t" => field = None,
                "c" => {
                    let (addr, cell) = open.take().unwrap();
                    out.insert(addr, cell);
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    out
}
