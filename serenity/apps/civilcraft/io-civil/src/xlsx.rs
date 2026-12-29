//! tables/xlsx.js (0.17.0, reached through landscape/xlsx.js): the one workbook writer. No library, no styles beyond the twelve
//! below. A workbook is `[{ name, rows: [[cell, ...], ...], cols?, freeze?, filter? }]` with
//! `cell = null | "text" | 12.5 | { v, f (formula, no "="), s (style key) }`.
//!
//! Strings are inline and never formulas: text a spreadsheet would take for a formula (= + - @ tab CR first) is stored with
//! quotePrefix when it has no style of its own. A formula carries its computed value. Sheet names are at most 31 characters,
//! none of `[]:*?/\`, unique. Not modelled: a style key that is also a JS Object property name ("constructor") counts as no style.

use crate::zipfile::{DosDate, zip};
use cc_civil::issues::iso_string;
use cc_civil::js::{num_to_string, slice16_range, trim};
use cc_civil::powerline_outputs::{QRow, quantities_xlsx_sheets, quantities_xlsx_title};
use serde_json::Value;

const STYLES: [&str; 12] = ["none", "head", "qty", "pct", "rate", "money", "bold", "boldMoney", "text", "int", "typed", "typedHead"];
fn style_of(key: Option<&Value>) -> usize {
    match key.and_then(Value::as_str) {
        Some(k) => STYLES.iter().position(|s| *s == k).unwrap_or(0),
        None => 0,
    }
}

fn styles_xml(currency: &str) -> String {
    let c = (if currency.is_empty() { "$" } else { currency }).replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">\n\
<numFmts count=\"4\"><numFmt numFmtId=\"164\" formatCode=\"#,##0.00\"/><numFmt numFmtId=\"165\" formatCode=\"0.0#%\"/><numFmt numFmtId=\"166\" formatCode=\"&quot;{c}&quot;#,##0.00##\"/><numFmt numFmtId=\"167\" formatCode=\"&quot;{c}&quot;#,##0.00\"/></numFmts>\n\
<fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/><family val=\"2\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/><family val=\"2\"/></font></fonts>\n\
<fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills>\n\
<borders count=\"2\"><border><left/><right/><top/><bottom/><diagonal/></border><border><left/><right/><top/><bottom style=\"thin\"><color auto=\"1\"/></bottom><diagonal/></border></borders>\n\
<cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs>\n\
<cellXfs count=\"12\">\n\
<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/>\n\
<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\"/>\n\
<xf numFmtId=\"164\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\n\
<xf numFmtId=\"165\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\n\
<xf numFmtId=\"166\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\n\
<xf numFmtId=\"167\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\n\
<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/>\n\
<xf numFmtId=\"167\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\" applyFont=\"1\"/>\n\
<xf numFmtId=\"49\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\n\
<xf numFmtId=\"1\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyNumberFormat=\"1\"/>\n\
<xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\" quotePrefix=\"1\"/>\n\
<xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"1\" xfId=\"0\" applyFont=\"1\" applyBorder=\"1\" quotePrefix=\"1\"/>\n\
</cellXfs>\n<cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles>\n</styleSheet>"
    )
}

/// `xmlText(s)`: escaped, and without the characters XML 1.0 forbids.
pub fn xml_text(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for ch in s.chars() {
        let u = u32::from(ch);
        let ok = matches!(u, 0x09 | 0x0a | 0x0d | 0x20..=0xd7ff | 0xe000..=0xfffd | 0x10000..=0x10ffff);
        if !ok {
            continue;
        }
        match ch {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

/// `colName(i)`: 0 = A, 26 = AA.
pub fn col_name(i: usize) -> String {
    let mut s = Vec::new();
    let mut i = i + 1;
    while i > 0 {
        let m = (i - 1) % 26;
        s.push(char::from(b'A' + m as u8));
        i = (i - 1) / 26;
    }
    s.iter().rev().collect()
}
/// `ref(r, c)`: "A1".
pub fn cell_ref(r: usize, c: usize) -> String {
    format!("{}{}", col_name(c), r + 1)
}
fn looks_like_formula(s: &str) -> bool {
    matches!(s.chars().next(), Some('=' | '+' | '-' | '@' | '\t' | '\r'))
}

/// `sheetName(name, used)`: at most 31 characters, none of `[]:*?/\`, unique (case-blind).
pub fn sheet_name(name: &str, used: &mut Vec<String>) -> String {
    let swapped: String = name.chars().map(|c| if matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') { ' ' } else { c }).collect();
    let stripped = swapped.trim_start_matches('\'').trim_end_matches('\'');
    let t = trim(stripped);
    let sliced = slice16_range(t, 0, Some(31));
    let base = if sliced.is_empty() { "Sheet".to_string() } else { sliced };
    let mut n = base.clone();
    let mut k = 2usize;
    while used.contains(&n.to_lowercase()) {
        n = format!("{} {}", slice16_range(&base, 0, Some(30 - i64::try_from(k.to_string().len()).unwrap_or(0))), k);
        k += 1;
    }
    used.push(n.to_lowercase());
    n
}

fn cell_xml(v: &Value, r: usize, c: usize) -> String {
    if matches!(v, Value::Null) || v.as_str() == Some("") {
        return String::new();
    }
    let owned;
    let cell: &Value = if v.is_object() {
        v
    } else {
        owned = cc_civil::jo! { "v" => v.clone() };
        &owned
    };
    let mut s = style_of(cell.get("s"));
    let vv = cell.get("v");
    let at = |s: usize| format!(" r=\"{}\"{}", cell_ref(r, c), if s != 0 { format!(" s=\"{s}\"") } else { String::new() });
    if cc_civil::js::truthy(cell.get("f")) {
        let val = match vv.and_then(Value::as_f64) {
            Some(n) if n.is_finite() => format!("<v>{}</v>", num_str(n)),
            _ => String::new(),
        };
        return format!("<c{}><f>{}</f>{}</c>", at(s), xml_text(&cc_civil::js::string_or_empty(cell.get("f"))), val);
    }
    if let Some(Value::Number(n)) = vv {
        let n = n.as_f64().unwrap_or(f64::NAN);
        return if n.is_finite() { format!("<c{}><v>{}</v></c>", at(s), num_str(n)) } else { String::new() };
    }
    let text = match vv {
        None => "undefined".to_string(),
        Some(Value::Null) => "null".to_string(),
        Some(Value::String(t)) => t.clone(),
        Some(Value::Bool(b)) => b.to_string(),
        Some(other) => cc_civil::js::to_js_string(other),
    };
    if looks_like_formula(&text) {
        s = if s == 0 {
            10
        } else if s == 1 {
            11
        } else {
            s
        };
    }
    format!("<c{} t=\"inlineStr\"><is><t xml:space=\"preserve\">{}</t></is></c>", at(s), xml_text(&text))
}
fn num_str(n: f64) -> String {
    if n == 0.0 { "0".to_string() } else { num_to_string(n) }
}

fn rows_of(sh: &Value) -> &[Value] {
    sh.get("rows").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}
fn freeze_of(sh: &Value) -> f64 {
    cc_civil::js::numf(sh.get("freeze"))
}
fn filter_range(sh: &Value) -> String {
    if !cc_civil::js::truthy(sh.get("filter")) {
        return String::new();
    }
    let rows = rows_of(sh);
    let width = rows.iter().map(|r| r.as_array().map_or(0, Vec::len)).max().unwrap_or(0);
    if width == 0 {
        return String::new();
    }
    let f = freeze_of(sh);
    let head = if f.is_finite() && f >= 1.0 { f as usize } else { 1 };
    format!("{}:{}", cell_ref(head - 1, 0), cell_ref(head.max(rows.len()) - 1, width - 1))
}

/// `A1:F12` to `$A$1:$F$12` (`replace(/([A-Z]+)(\d+)/g, '$$$1$$$2')`).
fn absolute(r: &str) -> String {
    let mut o = String::new();
    let cs: Vec<char> = r.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let mut j = i;
        while j < cs.len() && cs[j].is_ascii_uppercase() {
            j += 1;
        }
        let mut k = j;
        while k < cs.len() && cs[k].is_ascii_digit() {
            k += 1;
        }
        if j > i && k > j {
            o.push('$');
            o.extend(&cs[i..j]);
            o.push('$');
            o.extend(&cs[j..k]);
            i = k;
        } else {
            o.push(cs[i]);
            i += 1;
        }
    }
    o
}

fn sheet_xml(sh: &Value) -> String {
    let cols: String = sh
        .get("cols")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .enumerate()
                .map(|(i, w)| {
                    format!("<col min=\"{}\" max=\"{}\" width=\"{}\" customWidth=\"1\"/>", i + 1, i + 1, cc_civil::js::to_js_string(w))
                })
                .collect()
        })
        .unwrap_or_default();
    let rows: String = rows_of(sh)
        .iter()
        .enumerate()
        .map(|(r, row)| {
            let cells: String = row.as_array().map(|a| a.iter().enumerate().map(|(c, v)| cell_xml(v, r, c)).collect()).unwrap_or_default();
            format!("<row r=\"{}\">{}</row>", r + 1, cells)
        })
        .collect();
    let fz = freeze_of(sh);
    let freeze = if fz.is_finite() && fz != 0.0 {
        format!(
            "<sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"{}\" topLeftCell=\"A{}\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews>",
            num_to_string(fz),
            num_to_string(fz + 1.0)
        )
    } else {
        String::new()
    };
    let range = filter_range(sh);
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\">{}{}<sheetData>{}</sheetData>{}</worksheet>",
        freeze,
        if cols.is_empty() { String::new() } else { format!("<cols>{cols}</cols>") },
        rows,
        if range.is_empty() { String::new() } else { format!("<autoFilter ref=\"{range}\"/>") }
    )
}

/// The options of `writeXlsx(sheets, { title, creator, currency, created, stamp, compress })`.
#[derive(Clone, Debug)]
pub struct XlsxOpts {
    pub title: String,
    pub creator: String,
    pub currency: String,
    /// The workbook's creation time, ms since the epoch.
    pub created_ms: f64,
    /// The date on the zip entries; None = 1980-01-01 (two writes of one workbook are the same bytes).
    pub stamp: Option<DosDate>,
    pub compress: bool,
}
impl Default for XlsxOpts {
    fn default() -> Self {
        XlsxOpts { title: String::new(), creator: "CadCraft".into(), currency: "$".into(), created_ms: 0.0, stamp: None, compress: true }
    }
}

/// `writeXlsx(sheets, opts)`: the sheets as `.xlsx` bytes.
pub fn write_xlsx(sheets: &[Value], o: &XlsxOpts) -> Vec<u8> {
    let mut used = Vec::new();
    let named: Vec<(String, &Value)> =
        sheets.iter().map(|s| (sheet_name(&cc_civil::js::string_or_empty(s.get("name")), &mut used), s)).collect();
    let formulas = named.iter().any(|(_, s)| {
        rows_of(s).iter().any(|row| row.as_array().is_some_and(|a| a.iter().any(|v| v.is_object() && cc_civil::js::truthy(v.get("f")))))
    });
    let x = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let mut types = format!(
        "{x}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/>"
    );
    for i in 0..named.len() {
        types.push_str(&format!(
            "<Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>",
            i + 1
        ));
    }
    types.push_str("<Override PartName=\"/docProps/core.xml\" ContentType=\"application/vnd.openxmlformats-package.core-properties+xml\"/><Override PartName=\"/docProps/app.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.extended-properties+xml\"/></Types>");
    let rels = format!(
        "{x}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/><Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties\" Target=\"docProps/app.xml\"/></Relationships>"
    );
    let created = {
        let iso = iso_string(o.created_ms);
        // toISOString().replace(/\.\d+Z$/, 'Z')
        match iso.find('.') {
            Some(i) => format!("{}Z", iso.get(..i).unwrap_or("")),
            None => iso,
        }
    };
    let core = format!(
        "{x}<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\"><dc:title>{}</dc:title><dc:creator>{}</dc:creator><dcterms:created xsi:type=\"dcterms:W3CDTF\">{}</dcterms:created></cp:coreProperties>",
        xml_text(&o.title),
        xml_text(&o.creator),
        created
    );
    let app = format!(
        "{x}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\"><Application>{}</Application></Properties>",
        xml_text(&o.creator)
    );
    let mut wb = format!(
        "{x}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><bookViews><workbookView/></bookViews><sheets>"
    );
    for (i, (n, _)) in named.iter().enumerate() {
        wb.push_str(&format!("<sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>", xml_text(n), i + 1, i + 1));
    }
    wb.push_str("</sheets>");
    if named.iter().any(|(_, s)| !filter_range(s).is_empty()) {
        wb.push_str("<definedNames>");
        for (i, (n, s)) in named.iter().enumerate() {
            let r = filter_range(s);
            if r.is_empty() {
                continue;
            }
            // 'A1:F12' -> '$A$1:$F$12'
            let abs = absolute(&r);
            wb.push_str(&format!(
                "<definedName name=\"_xlnm._FilterDatabase\" localSheetId=\"{}\" hidden=\"1\">{}{}</definedName>",
                i,
                xml_text(&format!("'{}'!", n.replace('\'', "''"))),
                abs
            ));
        }
        wb.push_str("</definedNames>");
    }
    if formulas {
        wb.push_str("<calcPr calcId=\"191029\" fullCalcOnLoad=\"1\"/>");
    }
    wb.push_str("</workbook>");
    let mut wrels = format!("{x}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">");
    for i in 0..named.len() {
        wrels.push_str(&format!(
            "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{}.xml\"/>",
            i + 1,
            i + 1
        ));
    }
    wrels.push_str(&format!(
        "<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>",
        named.len() + 1
    ));
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("[Content_Types].xml".into(), types.into_bytes()),
        ("_rels/.rels".into(), rels.into_bytes()),
        ("docProps/core.xml".into(), core.into_bytes()),
        ("docProps/app.xml".into(), app.into_bytes()),
        ("xl/workbook.xml".into(), wb.into_bytes()),
        ("xl/_rels/workbook.xml.rels".into(), wrels.into_bytes()),
        ("xl/styles.xml".into(), styles_xml(&o.currency).into_bytes()),
    ];
    for (i, (_, s)) in named.iter().enumerate() {
        files.push((format!("xl/worksheets/sheet{}.xml", i + 1), sheet_xml(s).into_bytes()));
    }
    let date = o.stamp.unwrap_or(DosDate { year: 1980, month: 1, day: 1, hour: 0, minute: 0, second: 0 });
    zip(&files, o.compress, date)
}

/// powerline/outputs.js `quantitiesXlsx(rows, { title })`: the quantities as a workbook (creator "CivilCraft"). `title` None =
/// the catalog's `pl.out.q.title`; `now_ms` and `stamp` are the creation time and the zip's local date.
pub fn quantities_xlsx(rows: &[QRow], title: Option<&str>, now_ms: f64, stamp: DosDate, compress: bool) -> Vec<u8> {
    let sheets = quantities_xlsx_sheets(rows);
    let sheets: Vec<Value> = sheets.as_array().cloned().unwrap_or_default();
    let o = XlsxOpts {
        title: title.map_or_else(quantities_xlsx_title, str::to_string),
        creator: "CivilCraft".into(),
        currency: "$".into(),
        created_ms: now_ms,
        stamp: Some(stamp),
        compress,
    };
    write_xlsx(&sheets, &o)
}
