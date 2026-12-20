#![allow(clippy::cognitive_complexity, clippy::excessive_nesting)] // why: test code
#![allow(
    clippy::unwrap_used,
    clippy::too_many_lines,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::format_collect,
    clippy::format_push_string
)]

//! Export template on a mini workbook: 3 kept sheets, 2 removed ones (one
//! hidden), names, an external link, shared formulas, validations, links,
//! an OLE stub, printer settings, comments and document properties.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::PathBuf;

use catalog_import::export_template::{
    CellClass, ExportTemplate, ManifestCell, ToXlsx, ValueType, build_export_template,
    build_export_template_with_notes,
};
use zip::write::SimpleFileOptions;

const NS: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
const RNS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const KEPT: [&str; 3] = ["0. Инструкция", "1. Паспорт", "2. Модель"];

fn rels(items: &[(&str, &str, &str)]) -> String {
    let inner: String = items
        .iter()
        .map(|(id, ty, target)| {
            format!(r#"<Relationship Id="{id}" Type="{REL}/{ty}" Target="{target}"/>"#)
        })
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><Relationships \
            xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
            {inner}</Relationships>"
    )
}

fn sheet(head: &str, rows: &str, tail: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><worksheet xmlns=\"{NS}\" xmlns:r=\"{RNS}\" \
            xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\" \
            xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\
            \" xmlns:x14=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\">\
            {head}<sheetData>{rows}</sheetData>{tail}</worksheet>"
    )
}

fn shared_strings() -> String {
    let items = [
        "<si><t>Секретный текст только удалённого листа</t></si>", // 0
        "<si><t>Заголовок</t></si>",                               // 1
        "<si><t>Метка</t></si>",                                   // 2
        "<si><t>Адрес http://capex.gazprom-neft.local/View/1 конец</t></si>", // 3
        concat!(
            r#"<si><r><rPr><b/></rPr><t>Жирный</t></r><r><t xml:space="preserve"> хвост</t>"#,
            r#"</r></si>"#,
        ), // 4
        "<si><t>Да</t></si>",                                      // 5
        "<si><t>Нет</t></si>",                                     // 6
        "<si><t>Не, знаю</t></si>",                                // 7
        "<si><t>Книга \\\\tmn-stor\\share\\dir\\book.xlsx</t></si>", // 8
        "<si><t>Никогда не используется</t></si>",                 // 9
    ];
    format!(
        r#"<?xml version="1.0"?><sst xmlns="{NS}" count="30" uniqueCount="10">{}</sst>"#,
        items.concat()
    )
}

fn instruction_sheet(contents_block: bool) -> String {
    let rows = concat!(
        r#"<row r="1"><c r="A1" t="s"><v>4</v></c><c r="B1" t="s"><v>1</v></c></row>"#,
        r#"<row r="2"><c r="A2" t="str"><f>'2. Модель'!B2</f><v>3</v></c></row>"#,
        r#"<row r="3"><c r="B3" t="str"><f>Закрытый!A1</f><v>Секретный заголовок</v></c></row>"#,
        concat!(
            r#"<row r="4"><c r="B4"><f>[1]Sheet1!A1+1</f><v>6</v></c><c r="C4"><f>'1. "#,
            r#"Паспорт'!A2</f></c></row>"#,
        ),
        concat!(
            r#"<row r="5"><c r="A5" s="3" t="inlineStr"><is><t>Нормативы</t></is></c><c "#,
            r#"r="B5" s="3" t="str"><f>Нормативы!A1</f><v>Закрытый</v></c><c r="C5" "#,
            r#"t="inlineStr"><is><t>см. лист Нормативы тут</t></is></c></row>"#,
        ),
    );
    // The table of contents of the removed sheets and its leftovers.
    let block = if contents_block {
        concat!(
            concat!(
                r#"<row r="21"><c r="A21" s="3" t="inlineStr"><is><t>Нормативы</t></is></c>"#,
                r#"<c r="B21" s="3" t="str"><f>Нормативы!B1</f><v>Описание закрытого "#,
                r#"листа</v></c></row>"#,
            ),
            r#"<row r="22"><c r="A22" s="3" t="inlineStr"><is><t>Закр</t></is></c></row>"#,
            r#"<row r="177"><c r="A177" t="inlineStr"><is><t>Закрытый'!A1</t></is></c></row>"#,
        )
    } else {
        ""
    };
    let rows = format!("{rows}{block}");
    let tail = concat!(
        r#"<hyperlinks>"#,
        r#"<hyperlink ref="A1" location="'2. Модель'!A1" display="2. Модель"/>"#,
        r#"<hyperlink ref="A3" location="Закрытый!A1" display="Закрытый"/>"#,
        r#"<hyperlink ref="A4" location="Missing!A1" display="Missing"/>"#,
        r#"<hyperlink ref="A5" location="'1. Паспорт'!A1" display="1. Паспорт"/>"#,
        concat!(
            r#"</hyperlinks><pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" "#,
            r#"header="0.3" footer="0.3"/><drawing r:id="rId1"/>"#,
        )
    );
    sheet(r#"<dimension ref="A1:C4"/>"#, &rows, tail)
}

fn passport_sheet() -> String {
    let rows = concat!(
        r#"<row r="1"><c r="A1" t="s"><v>2</v></c></row>"#,
        r#"<row r="2"><c r="A2"><v>7</v></c></row>"#,
        r#"<row r="3"><c r="A3" t="s"><v>3</v></c></row>"#,
        r#"<row r="4"><c r="A4" t="s"><v>8</v></c></row>"#,
        r#"<row r="5"><c r="A5" t="b"><v>1</v></c><c r="B5" t="e"><v>#N/A</v></c></row>"#,
    );
    let tail = concat!(
        concat!(
            r##"<conditionalFormatting sqref="I9"><cfRule type="cellIs" dxfId="1" "##,
            r##"priority="1" operator="equal"><formula>#REF!</formula></cfRule>"##,
            r##"</conditionalFormatting>"##,
        ),
        concat!(
            r#"<conditionalFormatting sqref="I10"><cfRule type="expression" dxfId="1" "#,
            r#"priority="2"><formula>Закрытый!$A$1&gt;0</formula></cfRule>"#,
            r#"</conditionalFormatting>"#,
        ),
        concat!(
            r#"<conditionalFormatting sqref="A2"><cfRule type="expression" dxfId="1" "#,
            r#"priority="3"><formula>$A$2&gt;5</formula></cfRule></conditionalFormatting>"#,
        ),
        concat!(
            r#"<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" "#,
            r#"footer="0.3"/><pageSetup paperSize="9" orientation="portrait" r:id="rId1"/>"#,
        )
    );
    sheet(r#"<dimension ref="A1:B5"/>"#, rows, tail)
}

fn model_sheet() -> String {
    let head = concat!(
        r#"<sheetPr><outlinePr summaryBelow="0"/></sheetPr><dimension ref="A1:M12"/>"#,
        concat!(
            r#"<sheetViews><sheetView workbookViewId="0"><pane ySplit="1" topLeftCell="A2" "#,
            r#"activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>"#,
        ),
        concat!(
            r#"<sheetFormatPr defaultColWidth="0" defaultRowHeight="15" zeroHeight="1" "#,
            r#"outlineLevelRow="1"/>"#,
        ),
        concat!(
            r#"<cols><col min="1" max="1" width="7.4" customWidth="1"/><col min="9" "#,
            r#"max="16384" width="9.1" hidden="1"/></cols>"#,
        )
    );
    let rows = concat!(
        r#"<row r="1" hidden="1" outlineLevel="1"><c r="B1"><v>5</v></c></row>"#,
        r#"<row r="2" outlineLevel="1"><c r="B2"><v>3</v></c>"#,
        r#"<c r="C2"><f t="shared" ref="C2:C4" si="0">Dia*2</f><v>6</v></c>"#,
        r#"<c r="D2" t="str"><f>VLOOKUP(B2,Нормативы!$A$1:$B$3,2,0)</f><v> Да</v></c>"#,
        r#"<c r="E2"><f>SUM(B2:B3)</f><v>8</v></c>"#,
        r#"<c r="F2"><f>[1]Sheet1!A1+1</f><v>6</v></c>"#,
        r#"<c r="G2"><f>B2+1</f></c></row>"#,
        concat!(
            r#"<row r="3" hidden="1"><c r="B3"><v>5</v></c><c r="C3"><f t="shared" si="0"/>"#,
            r#"<v>10</v></c>"#,
        ),
        r#"<c r="D3"><f>Hidden*2</f><v>10</v></c></row>"#,
        concat!(
            r#"<row r="4"><c r="B4"><v>1</v></c><c r="C4"><f t="shared" si="0"/><v>2</v></c>"#,
            r#"<c r="D4" t="str"><f>IF(B4&gt;1,"x","")</f><v/></c></row>"#,
        ),
        r#"<row r="5"><c r="B5" t="b"><v>0</v></c><c r="C5" t="s"><v>4</v></c></row>"#,
    );
    let tail = concat!(
        r#"<mergeCells count="1"><mergeCell ref="A1:B1"/></mergeCells>"#,
        concat!(
            r#"<conditionalFormatting sqref="B2"><cfRule type="expression" dxfId="0" "#,
            r#"priority="1"><formula>$B$2&gt;0</formula></cfRule></conditionalFormatting>"#,
        ),
        r#"<dataValidations count="3">"#,
        concat!(
            r#"<dataValidation type="list" allowBlank="1" sqref="L2"><formula1>"#,
            r#"INDIRECT($B$2)</formula1></dataValidation>"#,
        ),
        concat!(
            r#"<dataValidation type="list" allowBlank="1" sqref="L3"><formula1>"#,
            r#"$B$10:$B$11</formula1></dataValidation>"#,
        ),
        concat!(
            r#"<dataValidation type="list" allowBlank="1" sqref="L4"><formula1>"#,
            r#"Нормативы!$B$1:$B$3</formula1></dataValidation>"#,
        ),
        r#"</dataValidations>"#,
        concat!(
            r#"<pageMargins left="0.7" right="0.7" top="0.75" bottom="0.75" header="0.3" "#,
            r#"footer="0.3"/><pageSetup paperSize="9" r:id="rId1"/>"#,
        ),
        concat!(
            r#"<ignoredErrors><ignoredError sqref="E2" unlockedFormula="1"/></ignoredErrors>"#,
            r#"<drawing r:id="rId2"/><legacyDrawing r:id="rId3"/>"#,
        ),
        concat!(
            r#"<oleObjects><mc:AlternateContent><mc:Choice Requires="x14"><oleObject "#,
            r#"progId="Лист" shapeId="3097" r:id="rId4"><objectPr r:id="rId5"/></oleObject>"#,
            r#"</mc:Choice><mc:Fallback><oleObject progId="Лист" shapeId="3097" r:id="rId4"/>"#,
            r#"</mc:Fallback></mc:AlternateContent></oleObjects>"#,
        ),
        concat!(
            r#"<extLst><ext uri="{CCE6A557-97BC-4b89-ADB6-D9C93CAAB3DF}">"#,
            r#"<x14:dataValidations count="4" "#,
            r#"xmlns:xm="http://schemas.microsoft.com/office/excel/2006/main">"#,
        ),
        concat!(
            r#"<x14:dataValidation type="list" allowBlank="1"><x14:formula1><xm:f>"#,
            r#"Нормативы!$B$1:$B$2</xm:f></x14:formula1><xm:sqref>M1</xm:sqref>"#,
            r#"</x14:dataValidation>"#,
        ),
        concat!(
            r#"<x14:dataValidation type="list" allowBlank="1"><x14:formula1><xm:f>"#,
            r#"Нормативы!$B$1:$B$3</xm:f></x14:formula1><xm:sqref>M2</xm:sqref>"#,
            r#"</x14:dataValidation>"#,
        ),
        concat!(
            r#"<x14:dataValidation type="list" allowBlank="1"><x14:formula1><xm:f>"#,
            r#"Нормативы!$C$1:$C$40</xm:f></x14:formula1><xm:sqref>M3</xm:sqref>"#,
            r#"</x14:dataValidation>"#,
        ),
        concat!(
            r#"<x14:dataValidation type="list" allowBlank="1"><x14:formula1><xm:f>"#,
            r#"Нормативы!$D$1:$D$2</xm:f></x14:formula1><xm:sqref>M4</xm:sqref>"#,
            r#"</x14:dataValidation>"#,
        ),
        r#"</x14:dataValidations></ext></extLst>"#
    );
    sheet(head, rows, tail)
}

fn secret_sheet() -> String {
    let rows = concat!(
        r#"<row r="1"><c r="A1"><v>10</v></c><c r="B1" t="s"><v>0</v></c></row>"#,
        r#"<row r="2"><c r="A2" t="s"><v>9</v></c></row>"#
    );
    sheet("", rows, r#"<legacyDrawing r:id="rId1"/>"#)
}

fn norms_sheet() -> String {
    let mut rows = String::from(concat!(
        r#"<row r="1"><c r="A1" t="s"><v>5</v></c><c r="B1" t="s"><v>5</v></c><c r="D1">"#,
        r#"<v>1.5999999999999999</v></c></row><row r="2"><c r="A2" t="s"><v>6</v></c><c "#,
        r#"r="B2" t="s"><v>6</v></c><c r="D2"><v>2</v></c></row><row r="3"><c r="B3" "#,
        r#"t="s"><v>7</v></c></row>"#,
    ));
    for r in 1..=40 {
        rows = rows.replace(
            &format!(r#"<row r="{r}">"#),
            &format!(r#"<row r="{r}"><c r="C{r}" t="inlineStr"><is><t>0123456789</t></is></c>"#),
        );
        if r > 3 {
            rows.push_str(&format!(
                r#"<row r="{r}"><c r="C{r}" t="inlineStr"><is><t>0123456789</t></is></c></row>"#
            ));
        }
    }
    sheet("", &rows, "")
}

fn drawing(descr: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><xdr:wsDr \
            xmlns:xdr=\"http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing\
            \" xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
            <xdr:twoCellAnchor><xdr:from><xdr:col>1</xdr:col><xdr:colOff>0</xdr:colOff>\
            <xdr:row>1</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from><xdr:to><xdr:col>\
            2</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>2</xdr:row><xdr:rowOff>\
            0</xdr:rowOff></xdr:to><xdr:pic><xdr:nvPicPr><xdr:cNvPr id=\"2\" name=\"Logo\" \
            descr=\"{descr}\"/><xdr:cNvPicPr/></xdr:nvPicPr><xdr:blipFill><a:blip \
            xmlns:r=\"{RNS}\" r:embed=\"rId1\"/></xdr:blipFill></xdr:pic><xdr:clientData/>\
            </xdr:twoCellAnchor><xdr:twoCellAnchor><xdr:from><xdr:col>3</xdr:col>\
            <xdr:colOff>0</xdr:colOff><xdr:row>3</xdr:row><xdr:rowOff>0</xdr:rowOff>\
            </xdr:from><xdr:to><xdr:col>4</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>\
            4</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to><xdr:sp macro=\"\" textlink=\"\">\
            <xdr:nvSpPr><xdr:cNvPr id=\"3097\" name=\"Object 25\" hidden=\"1\"/><xdr:cNvSpPr/>\
            </xdr:nvSpPr></xdr:sp><xdr:clientData/></xdr:twoCellAnchor></xdr:wsDr>"
    )
}

fn workbook_xml() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><workbook xmlns=\"{NS}\" xmlns:r=\"{RNS}\" \
            xmlns:mc=\"http://schemas.openxmlformats.org/markup-compatibility/2006\">\
            <fileVersion appName=\"xl\"/><workbookPr date1904=\"0\"/><mc:AlternateContent>\
            <mc:Choice Requires=\"x15\"><x15ac:absPath url=\"\\\\tmn-stor\\Cost_models\\ПАТ\\\" \
            xmlns:x15ac=\"http://schemas.microsoft.com/office/spreadsheetml/2010/11/ac\"/>\
            </mc:Choice></mc:AlternateContent><bookViews><workbookView activeTab=\"3\" \
            firstSheet=\"1\"/></bookViews><sheets><sheet name=\"0. Инструкция\" sheetId=\"28\" \
            r:id=\"rId1\"/><sheet name=\"1. Паспорт\" sheetId=\"26\" r:id=\"rId2\"/><sheet \
            name=\"Закрытый\" sheetId=\"1\" state=\"hidden\" r:id=\"rId3\"/><sheet name=\"2. \
            Модель\" sheetId=\"8\" r:id=\"rId4\"/><sheet name=\"Нормативы\" sheetId=\"9\" \
            r:id=\"rId5\"/></sheets><externalReferences><externalReference r:id=\"rId10\"/>\
            </externalReferences><definedNames><definedName name=\"Dia\">'2. \
            Модель'!$B$2</definedName><definedName name=\"Hidden\">\
            Закрытый!$A$1</definedName><definedName name=\"Broken\">#REF!</definedName>\
            <definedName name=\"Ext\">[1]Sheet1!$A$1</definedName><definedName \
            name=\"_xlnm.Print_Area\" localSheetId=\"4\">Нормативы!$A$1:$B$5</definedName>\
            </definedNames><calcPr calcId=\"162913\" iterate=\"1\"/></workbook>"
    )
}

fn build_zip(contents_block: bool) -> Vec<u8> {
    let ct = concat!(
        concat!(
            r#"<?xml version="1.0"?><Types "#,
            r#"xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
        ),
        concat!(
            r#"<Default Extension="png" ContentType="image/png"/><Default Extension="bin" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.print"#,
            r#"erSettings"/>"#,
        ),
        concat!(
            r#"<Default Extension="rels" "#,
            r#"ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
        ),
        concat!(
            r#"<Default Extension="vml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.vmlDrawing"/>"#,
            r#"<Default Extension="xlsx" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"#,
            r#""/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/workbook.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"#,
            r#".main+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/worksheets/sheet1.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.works"#,
            r#"heet+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/worksheets/sheet2.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.works"#,
            r#"heet+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/worksheets/sheet3.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.works"#,
            r#"heet+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/worksheets/sheet4.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.works"#,
            r#"heet+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/worksheets/sheet5.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.works"#,
            r#"heet+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/sharedStrings.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.share"#,
            r#"dStrings+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/styles.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.style"#,
            r#"s+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/drawings/drawing1.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/drawings/drawing2.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/calcChain.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.calcC"#,
            r#"hain+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/comments1.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.comme"#,
            r#"nts+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/xl/externalLinks/externalLink1.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.exter"#,
            r#"nalLink+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/docProps/core.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,
        ),
        concat!(
            r#"<Override PartName="/docProps/app.xml" "#,
            r#"ContentType="application/vnd.openxmlformats-officedocument.extended-properties"#,
            r#"+xml"/></Types>"#,
        )
    );
    let styles = format!(
        "<?xml version=\"1.0\"?><styleSheet xmlns=\"{NS}\"><fills count=\"2\"><fill>\
            <patternFill patternType=\"none\"/></fill><fill><patternFill \
            patternType=\"gray125\"/></fill></fills><cellXfs count=\"1\"><xf numFmtId=\"0\" \
            fillId=\"0\"/></cellXfs><dxfs count=\"2\"><dxf><font><b/></font></dxf><dxf><font>\
            <i/></font></dxf></dxfs></styleSheet>"
    );
    let core = concat!(
        r#"<?xml version="1.0"?><cp:coreProperties "#,
        r#"xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties"#,
        r#"" xmlns:dc="http://purl.org/dc/elements/1.1/" "#,
        r#"xmlns:dcterms="http://purl.org/dc/terms/" "#,
        r#"xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"><dc:creator>Иванов Иван "#,
        r#"Иванович</dc:creator><cp:lastModifiedBy>Петров Пётр</cp:lastModifiedBy>"#,
        r#"<dcterms:created xsi:type="dcterms:W3CDTF">2026-08-17T09:21:53Z</dcterms:created>"#,
        r#"</cp:coreProperties>"#,
    );
    let app = concat!(
        r#"<?xml version="1.0"?><Properties "#,
        r#"xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties" "#,
        r#"xmlns:vt="http://schemas.openxmlformats.org/officeDocument/2006/docPropsVTypes">"#,
        r#"<Company>NTCuser</Company><TitlesOfParts><vt:vector size="2" baseType="lpstr">"#,
        r#"<vt:lpstr>Закрытый</vt:lpstr><vt:lpstr>Нормативы</vt:lpstr></vt:vector>"#,
        r#"</TitlesOfParts></Properties>"#,
    );
    let ext_link = concat!(
        r#"<?xml version="1.0"?><externalLink "#,
        r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><externalBook "#,
        r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" "#,
        r#"r:id="rId1"><sheetNames><sheetName val="Sheet1"/></sheetNames><sheetDataSet>"#,
        r#"<sheetData sheetId="0"><row r="1"><cell r="A1"><v>5</v></cell></row></sheetData>"#,
        r#"</sheetDataSet></externalBook></externalLink>"#,
    );
    let parts: Vec<(&str, Vec<u8>)> = vec![
        ("[Content_Types].xml", ct.into()),
        ("_rels/.rels", rels(&[
            ("rId1", "officeDocument", "xl/workbook.xml"),
            ("rId2", "extended-properties", "docProps/app.xml"),
        ]).replace(
            "extended-properties\" Target=\"docProps/app.xml\"/>",
            concat!(
                "extended-properties\" Target=\"docProps/app.xml\"/>",
                "<Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/package/2006/",
                "relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>",
            ),
        ).into()),
        ("docProps/core.xml", core.into()),
        ("docProps/app.xml", app.into()),
        ("xl/workbook.xml", workbook_xml().into()),
        ("xl/_rels/workbook.xml.rels", rels(&[
            ("rId1", "worksheet", "worksheets/sheet1.xml"),
            ("rId2", "worksheet", "worksheets/sheet2.xml"),
            ("rId3", "worksheet", "worksheets/sheet3.xml"),
            ("rId4", "worksheet", "worksheets/sheet4.xml"),
            ("rId5", "worksheet", "worksheets/sheet5.xml"),
            ("rId10", "externalLink", "externalLinks/externalLink1.xml"),
            ("rId11", "sharedStrings", "sharedStrings.xml"),
            ("rId12", "styles", "styles.xml"),
            ("rId13", "calcChain", "calcChain.xml"),
        ]).into()),
        ("xl/sharedStrings.xml", shared_strings().into()),
        ("xl/styles.xml", styles.into()),
        ("xl/calcChain.xml", br#"<calcChain xmlns="x"><c r="A2" i="28"/></calcChain>"#.to_vec()),
        ("xl/externalLinks/externalLink1.xml", ext_link.into()),
        ("xl/externalLinks/_rels/externalLink1.xml.rels", format!(
            "<?xml version=\"1.0\"?><Relationships \
                xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
                <Relationship Id=\"rId1\" Type=\"{REL}/externalLinkPath\" \
                Target=\"/dir/Мобильный.xlsx\" TargetMode=\"External\"/></Relationships>"
        ).into()),
        ("xl/worksheets/sheet1.xml", instruction_sheet(contents_block).into()),
        (
            "xl/worksheets/_rels/sheet1.xml.rels",
            rels(&[
                ("rId1", "drawing", "../drawings/drawing1.xml"),
            ])
            .into(),
        ),
        ("xl/worksheets/sheet2.xml", passport_sheet().into()),
        (
            "xl/worksheets/_rels/sheet2.xml.rels",
            rels(&[
                ("rId1", "printerSettings", "../printerSettings/printerSettings1.bin"),
            ])
            .into(),
        ),
        ("xl/worksheets/sheet3.xml", secret_sheet().into()),
        (
            "xl/worksheets/_rels/sheet3.xml.rels",
            rels(&[
                ("rId1", "vmlDrawing", "../drawings/vmlDrawing1.vml"),
                ("rId2", "comments", "../comments1.xml"),
            ])
            .into(),
        ),
        ("xl/worksheets/sheet4.xml", model_sheet().into()),
        ("xl/worksheets/_rels/sheet4.xml.rels", rels(&[
            ("rId1", "printerSettings", "../printerSettings/printerSettings2.bin"),
            ("rId2", "drawing", "../drawings/drawing2.xml"),
            ("rId3", "vmlDrawing", "../drawings/vmlDrawing2.vml"),
            ("rId4", "package", "../embeddings/book.xlsx"),
            ("rId5", "image", "../media/image10.emf"),
        ]).into()),
        ("xl/worksheets/sheet5.xml", norms_sheet().into()),
        ("xl/comments1.xml", b"<comments>secret comment</comments>".to_vec()),
        ("xl/drawings/vmlDrawing1.vml", b"<xml>vml1</xml>".to_vec()),
        ("xl/drawings/vmlDrawing2.vml", b"<xml>vml2</xml>".to_vec()),
        ("xl/embeddings/book.xlsx", b"PK embedded workbook".to_vec()),
        ("xl/printerSettings/printerSettings1.bin", b"\\\\tmn17\\printer".to_vec()),
        ("xl/printerSettings/printerSettings2.bin", b"\\\\tmn17\\printer".to_vec()),
        ("xl/drawings/drawing1.xml", drawing("http://portal.gazprom-neft.local/logo.png").into()),
        (
            "xl/drawings/_rels/drawing1.xml.rels",
            rels(&[
                ("rId1", "image", "../media/image1.png"),
            ])
            .into(),
        ),
        ("xl/drawings/drawing2.xml", drawing("Логотип").into()),
        (
            "xl/drawings/_rels/drawing2.xml.rels",
            rels(&[
                ("rId1", "image", "../media/image2.png"),
            ])
            .into(),
        ),
        ("xl/media/image1.png", b"\x89PNG-1".to_vec()),
        ("xl/media/image2.png", b"\x89PNG-2".to_vec()),
        ("xl/media/image10.emf", b"EMF".to_vec()),
    ];
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, body) in parts {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(&body).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

struct Fixture {
    dir: tempfile::TempDir,
    path: PathBuf,
    template: ExportTemplate,
}

fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mini.xlsx");
    std::fs::write(&path, build_zip(true)).unwrap();
    let template = build_export_template(&path, &KEPT).unwrap();
    Fixture {
        dir,
        path,
        template,
    }
}

impl Fixture {
    fn text(&self, part: &str) -> String {
        String::from_utf8(
            self.template
                .parts
                .get(part)
                .unwrap_or_else(|| panic!("no part {part}"))
                .clone(),
        )
        .unwrap()
    }

    fn instruction(&self) -> String {
        self.text("xl/worksheets/sheet1.xml")
    }

    fn passport(&self) -> String {
        self.text("xl/worksheets/sheet2.xml")
    }

    fn model(&self) -> String {
        self.text("xl/worksheets/sheet4.xml")
    }

    fn cell(&self, sheet: usize, addr: &str) -> &ManifestCell {
        self.template.manifest.sheets[sheet]
            .cells
            .iter()
            .find(|c| c.addr == addr)
            .unwrap_or_else(|| panic!("no cell {addr}"))
    }

    fn everything(&self) -> String {
        self.template
            .parts
            .values()
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// The text of the cell `addr` in sheet XML `xml`.
fn cell_xml<'a>(xml: &'a str, addr: &str) -> &'a str {
    let start = xml
        .find(&format!(r#"<c r="{addr}""#))
        .unwrap_or_else(|| panic!("no <c r={addr}> in the sheet"));
    let rest = &xml[start..];
    let tag_end = rest.find('>').unwrap();
    let end = if rest[..tag_end].ends_with('/') {
        tag_end + 1
    } else {
        rest.find("</c>").unwrap() + 4
    };
    &rest[..end]
}

#[test]
fn template_has_three_sheets_only() {
    let f = fixture();
    let wb = f.text("xl/workbook.xml");
    assert_eq!(wb.matches("<sheet ").count(), 3, "{wb}");
    for gone in ["Закрытый", "Нормативы", "hidden", "activeTab", "firstSheet"] {
        assert!(!wb.contains(gone), "{gone} in {wb}");
    }
    assert!(wb.contains(r#"date1904="0""#));
    assert!(wb.contains(r#"fullCalcOnLoad="1""#));
    let sheet_parts: BTreeSet<_> = f
        .template
        .parts
        .keys()
        .filter(|p| p.starts_with("xl/worksheets/sheet"))
        .cloned()
        .collect();
    assert_eq!(
        sheet_parts,
        BTreeSet::from([
            "xl/worksheets/sheet1.xml".to_owned(),
            "xl/worksheets/sheet2.xml".to_owned(),
            "xl/worksheets/sheet4.xml".to_owned()
        ])
    );
    let names: Vec<_> = f
        .template
        .manifest
        .sheets
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(names, KEPT);
    // The reader of the importer opens it as a three-sheet workbook.
    let out = f.dir.path().join("template.xlsx");
    std::fs::write(&out, f.template.to_xlsx().unwrap()).unwrap();
    let wb = catalog_import::xlsx::open(&out).unwrap();
    assert!(KEPT.iter().all(|s| wb.has_sheet(s)));
    assert!(!wb.has_sheet("Закрытый") && !wb.has_sheet("Нормативы"));
    let _ = &f.path;
}

#[test]
fn template_has_no_defined_names_or_external_links() {
    let f = fixture();
    let wb = f.text("xl/workbook.xml");
    for gone in [
        "definedName",
        "externalReference",
        "absPath",
        "mc:AlternateContent",
    ] {
        assert!(!wb.contains(gone), "{gone} in {wb}");
    }
    assert!(f.template.parts.keys().all(|p| !p.contains("externalLink")));
    let all = f.everything();
    assert!(!all.contains("[1]"), "external book reference left");
    assert!(!all.contains("externalLink"));
    let rels = f.text("xl/_rels/workbook.xml.rels");
    assert!(!rels.contains("externalLink") && !rels.contains("calcChain"));
}

#[test]
fn template_has_no_dangling_relationships() {
    let f = fixture();
    let mut checked = 0;
    for (part, body) in &f.template.parts {
        if !part.ends_with(".rels") {
            continue;
        }
        let xml = String::from_utf8(body.clone()).unwrap();
        let base = if part == "_rels/.rels" {
            String::new()
        } else {
            let (dir, file) = part.rsplit_once("/_rels/").unwrap();
            format!("{dir}/{}", file.trim_end_matches(".rels"))
        };
        let ids: BTreeSet<String> = xml
            .split("Id=\"")
            .skip(1)
            .map(|s| s.split('"').next().unwrap().to_owned())
            .collect();
        for target in xml
            .split("Target=\"")
            .skip(1)
            .map(|s| s.split('"').next().unwrap())
        {
            let mut segs: Vec<&str> = base.split('/').collect();
            segs.pop();
            for seg in target.split('/') {
                match seg {
                    ".." => {
                        segs.pop();
                    }
                    "." | "" => {}
                    s => segs.push(s),
                }
            }
            let resolved = segs.join("/");
            assert!(
                f.template.parts.contains_key(&resolved),
                "{part}: dangling {target} -> {resolved}"
            );
            checked += 1;
        }
        // Every r:id / r:embed used by the source part must exist in its rels.
        if base.ends_with(".xml") && f.template.parts.contains_key(&base) {
            let src = String::from_utf8(f.template.parts[&base].clone()).unwrap();
            let used_ids: Vec<String> = ["r:id=\"", "r:embed=\""]
                .iter()
                .flat_map(|key| src.split(key).skip(1))
                .map(|s| s.split('"').next().unwrap().to_owned())
                .collect();
            for used in used_ids {
                if base == "xl/workbook.xml" || ids.contains(&used) {
                    continue;
                }
                panic!("{base}: r:id {used} has no relationship");
            }
        }
    }
    assert!(checked >= 8, "checked only {checked} relationships");
    // Sheets use r:id only where a relationship remains.
    assert!(f.model().contains(r#"<drawing r:id="rId2"/>"#));
    assert!(!f.model().contains("legacyDrawing") && !f.model().contains("oleObject"));
    assert!(f.passport().contains("<pageSetup") && !f.passport().contains("r:id"));
    // Every part has a content type.
    let ct = f.text("[Content_Types].xml");
    for part in f.template.parts.keys() {
        let ext = part.rsplit('.').next().unwrap();
        assert!(
            ct.contains(&format!(r#"PartName="/{part}""#))
                || ct.contains(&format!(r#"Extension="{ext}""#)),
            "no content type for {part}"
        );
    }
    assert!(!ct.contains("sheet3.xml") && !ct.contains("calcChain") && !ct.contains("comments"));
}

#[test]
fn template_drops_calc_chain_ole_printer_settings_and_comments_of_removed_sheets() {
    let f = fixture();
    for part in f.template.parts.keys() {
        for gone in [
            "calcChain",
            "embeddings",
            "printerSettings",
            "comments",
            "vml",
            "image10",
            "sheet3",
            "sheet5",
        ] {
            assert!(!part.contains(gone), "{part} should be gone");
        }
    }
    assert!(f.template.parts.contains_key("xl/media/image1.png"));
    assert!(f.template.parts.contains_key("xl/media/image2.png"));
    assert!(f.template.parts.contains_key("xl/drawings/drawing1.xml"));
    let d2 = f.text("xl/drawings/drawing2.xml");
    assert!(!d2.contains("Object 25") && !d2.contains("hidden"), "{d2}");
    assert!(d2.contains("Logo"));
}

#[test]
fn template_shared_strings_contain_only_used_strings() {
    let f = fixture();
    let sst = f.text("xl/sharedStrings.xml");
    // Used by the kept sheets: 4, 1 (sheet 1), 2, 3, 8 (sheet 2), 4 again (model).
    assert_eq!(sst.matches("<si>").count(), 5, "{sst}");
    assert!(sst.contains(r#"uniqueCount="5""#));
    for gone in ["Секретный", "Никогда", "Да</t>", "Нет</t>", "Не, знаю"]
    {
        assert!(!sst.contains(gone), "{gone} in {sst}");
    }
    assert!(sst.contains("Заголовок") && sst.contains("Метка") && sst.contains("Жирный"));
    // Rich text runs survive.
    assert!(sst.contains("<rPr><b/></rPr>") && sst.contains(r#"xml:space="preserve""#));
}

#[test]
fn template_rewrites_string_indexes_consistently() {
    let f = fixture();
    // Order of first use: 4 -> 0, 1 -> 1 (sheet 1), 2 -> 2, 3 -> 3, 8 -> 4 (sheet 2).
    assert!(cell_xml(&f.instruction(), "A1").contains(r#"t="s"><v>0</v>"#));
    assert!(cell_xml(&f.instruction(), "B1").contains(r#"t="s"><v>1</v>"#));
    assert!(cell_xml(&f.passport(), "A1").contains(r#"t="s"><v>2</v>"#));
    assert!(cell_xml(&f.passport(), "A3").contains(r#"t="s"><v>3</v>"#));
    assert!(cell_xml(&f.passport(), "A4").contains(r#"t="s"><v>4</v>"#));
    // The model sheet reuses the rich string.
    assert!(cell_xml(&f.model(), "C5").contains(r#"t="s"><v>0</v>"#));
    // Every index resolves.
    let sst = f.text("xl/sharedStrings.xml");
    let count = sst.matches("<si>").count();
    for xml in [f.instruction(), f.passport(), f.model()] {
        for chunk in xml.split(r#"t="s"><v>"#).skip(1) {
            let idx: usize = chunk.split('<').next().unwrap().parse().unwrap();
            assert!(idx < count);
        }
    }
    assert!(sst.contains(r#"count="6""#), "total references: {sst}");
}

#[test]
fn template_scrubs_internal_urls_unc_paths_and_alt_text() {
    let f = fixture();
    let sst = f.text("xl/sharedStrings.xml");
    assert!(sst.contains("Адрес  конец"), "{sst}");
    assert!(sst.contains("Книга "), "{sst}");
    let d1 = f.text("xl/drawings/drawing1.xml");
    assert!(!d1.contains("descr"), "{d1}");
    assert!(
        f.text("xl/drawings/drawing2.xml")
            .contains(r#"descr="Логотип""#)
    );
    // A cell that is only the name of a removed sheet is emptied and marked;
    // a name inside longer text is left alone (only the contents block and
    // addresses are cleaned).
    let i = f.instruction();
    assert_eq!(cell_xml(&i, "A5"), r#"<c r="A5" s="3"/>"#);
    assert_eq!(cell_xml(&i, "B5"), r#"<c r="B5" s="3"/>"#);
    assert!(
        cell_xml(&i, "C5").contains("<t>см. лист Нормативы тут</t>"),
        "{}",
        cell_xml(&i, "C5")
    );
    assert!(f.cell(0, "A5").blanked && f.cell(0, "A5").class == CellClass::Constant);
    assert!(!f.cell(0, "B5").has_cached_value && f.cell(0, "B5").blanked);
    assert_eq!(f.cell(0, "B5").class, CellClass::FormulaDerived);
    assert!(!f.cell(0, "C5").blanked);
    let all = f.everything();
    for bad in [
        "gazprom-neft",
        ".local",
        "\\\\",
        "capex.",
        "NTCuser",
        "tmn-stor",
        ".xlsx\"",
        "Закрытый",
    ] {
        assert!(!all.contains(bad), "{bad:?} left in the package");
    }
}

#[test]
fn template_scrubs_document_properties() {
    let f = fixture();
    let core = f.text("docProps/core.xml");
    let app = f.text("docProps/app.xml");
    for gone in [
        "Иванов",
        "Петров",
        "creator",
        "lastModifiedBy",
        "2026-08-17",
    ] {
        assert!(!core.contains(gone), "{gone} in {core}");
    }
    for gone in [
        "NTCuser",
        "Company",
        "Закрытый",
        "Нормативы",
        "TitlesOfParts",
    ] {
        assert!(!app.contains(gone), "{gone} in {app}");
    }
    let root = f.text("_rels/.rels");
    assert!(root.contains("docProps/core.xml") && root.contains("docProps/app.xml"));
    assert!(!f.template.parts.contains_key("docProps/custom.xml"));
}

#[test]
fn template_keeps_hidden_rows_grouping_merges_and_freeze_panes() {
    let f = fixture();
    let m = f.model();
    assert!(
        m.contains(r#"<row r="1" hidden="1" outlineLevel="1">"#),
        "{m}"
    );
    assert!(m.contains(r#"<row r="2" outlineLevel="1">"#));
    assert!(m.contains(r#"zeroHeight="1""#) && m.contains(r#"outlineLevelRow="1""#));
    assert!(m.contains(r#"<col min="9" max="16384" width="9.1" hidden="1"/>"#));
    assert!(m.contains(r#"<mergeCell ref="A1:B1"/>"#));
    assert!(
        m.contains(r#"<pane ySplit="1" topLeftCell="A2" activePane="bottomLeft" state="frozen"/>"#)
    );
    assert!(m.contains(r#"<outlinePr summaryBelow="0"/>"#));
    assert!(m.contains(r#"<ignoredError sqref="E2" unlockedFormula="1"/>"#));
}

#[test]
fn template_keeps_only_formulas_that_read_the_three_sheets() {
    let f = fixture();
    let m = f.model();
    // Class A, names substituted by addresses, shared group unshared.
    assert!(
        cell_xml(&m, "C2").contains("<f>'2. Модель'!$B$2*2</f>"),
        "{}",
        cell_xml(&m, "C2")
    );
    assert!(cell_xml(&m, "C3").contains("<f>'2. Модель'!$B$2*2</f>"));
    assert!(cell_xml(&m, "E2").contains("<f>SUM(B2:B3)</f><v>8</v>"));
    assert!(!m.contains("t=\"shared\""));
    // Class B: no formula, typed cached value stays (inline string / number).
    let d2 = cell_xml(&m, "D2");
    assert!(
        !d2.contains("<f>") && d2.contains(r#"t="inlineStr""#),
        "{d2}"
    );
    assert!(d2.contains(r#"<t xml:space="preserve"> Да</t>"#), "{d2}");
    let d3 = cell_xml(&m, "D3");
    assert!(!d3.contains("<f>") && d3.contains("<v>10</v>"), "{d3}");
    // Class C: external, value of the cache.
    let f2 = cell_xml(&m, "F2");
    assert!(!f2.contains("<f>") && f2.contains("<v>6</v>"), "{f2}");
    // A formula without a cache stays a live formula (the exporter fills it).
    assert!(cell_xml(&m, "G2").contains("<f>B2+1</f>"));
    // Nothing that is left names a removed sheet, a name or an external book.
    for xml in [f.instruction(), f.passport(), m] {
        for f in xml
            .split("<f>")
            .skip(1)
            .map(|s| s.split("</f>").next().unwrap())
        {
            assert!(
                !f.contains("Закрытый") && !f.contains("Нормативы") && !f.contains('['),
                "{f}"
            );
            assert!(!f.contains("Dia") && !f.contains("Hidden"), "{f}");
        }
    }
    let i = f.instruction();
    assert!(cell_xml(&i, "A2").contains("<f>'2. Модель'!B2</f>"));
    assert!(cell_xml(&i, "C4").contains("<f>'1. Паспорт'!A2</f>"));
    let b3 = cell_xml(&i, "B3");
    assert!(
        !b3.contains("<f>") && b3.contains("Секретный заголовок"),
        "{b3}"
    );
    assert!(!cell_xml(&i, "B4").contains("<f>"));
}

#[test]
fn template_converts_fitting_validation_lists_to_literals_and_drops_the_rest() {
    let f = fixture();
    let m = f.model();
    // INDIRECT dropped, same-sheet range kept, removed-sheet list with a comma dropped.
    assert!(!m.contains("INDIRECT") && !m.contains("Нормативы") && !m.contains("x14:"));
    assert!(
        m.contains(r#"sqref="L3"><formula1>$B$10:$B$11</formula1>"#),
        "{m}"
    );
    assert!(!m.contains(r#"sqref="L2""#) && !m.contains(r#"sqref="L4""#));
    // x14 list converted into a classic one with the values of the removed sheet.
    assert!(
        m.contains(r#"sqref="M1"><formula1>"Да,Нет"</formula1>"#),
        "{m}"
    );
    assert!(!m.contains(r#"sqref="M2""#), "list with a comma must go");
    assert!(
        !m.contains(r#"sqref="M3""#),
        "list over 255 characters must go"
    );
    // Numbers are written as Excel shows them (15 significant digits).
    assert!(
        m.contains(r#"sqref="M4"><formula1>"1.6,2"</formula1>"#),
        "{m}"
    );
    assert!(m.contains(r#"<dataValidations count="3">"#), "{m}");
    assert!(!m.contains("extLst"));
    // Order: validations before page setup.
    assert!(m.find("<dataValidations").unwrap() < m.find("<pageMargins").unwrap());
}

#[test]
fn dropped_validations_are_reported() {
    let f = fixture();
    let (_, notes) = build_export_template_with_notes(&f.path, &KEPT).unwrap();
    let dropped = notes
        .iter()
        .filter(|n| n.contains("a validation was dropped"))
        .count();
    // L2, L4, M2 and M3 of the model sheet (see the test above) and the INDIRECT one.
    assert!(dropped >= 4, "{notes:?}");
}

#[test]
fn template_drops_links_to_removed_sheets_but_keeps_navigation_inside() {
    let f = fixture();
    let i = f.instruction();
    assert!(i.contains(r#"location="'2. Модель'!A1""#));
    assert!(i.contains(r#"location="'1. Паспорт'!A1""#));
    assert!(!i.contains(r#"location="Закрытый"#) && !i.contains("Missing"));
    assert_eq!(i.matches("<hyperlink ").count(), 2);
}

#[test]
fn template_keeps_conditional_formats_without_references_to_removed_sheets() {
    let f = fixture();
    let p = f.passport();
    assert_eq!(p.matches("<conditionalFormatting").count(), 1, "{p}");
    assert!(p.contains("$A$2&gt;5"));
    assert!(!p.contains("#REF!") && !p.contains("Закрытый"));
    assert!(f.model().contains("$B$2&gt;0"));
}

fn by_addr(f: &Fixture, sheet: usize) -> BTreeMap<String, (CellClass, bool)> {
    f.template.manifest.sheets[sheet]
        .cells
        .iter()
        .map(|c| (c.addr.clone(), (c.class, c.has_cached_value)))
        .collect()
}

#[test]
fn manifest_classifies_cells_a_b_c_and_constants() {
    let f = fixture();
    let i = by_addr(&f, 0);
    assert_eq!(i["A1"].0, CellClass::Constant);
    assert_eq!(i["A2"].0, CellClass::FormulaSelfContained);
    assert_eq!(i["B3"].0, CellClass::FormulaDerived);
    assert_eq!(i["B4"].0, CellClass::FormulaExternal);
    assert_eq!(i["C4"], (CellClass::FormulaSelfContained, false));
    let m = by_addr(&f, 2);
    assert_eq!(m["B2"].0, CellClass::Constant);
    assert_eq!(m["C2"].0, CellClass::FormulaSelfContained);
    assert_eq!(m["C3"].0, CellClass::FormulaSelfContained);
    assert_eq!(m["C4"].0, CellClass::FormulaSelfContained);
    assert_eq!(m["D2"].0, CellClass::FormulaDerived);
    assert_eq!(
        m["D3"].0,
        CellClass::FormulaDerived,
        "name Hidden -> removed sheet"
    );
    assert_eq!(m["F2"].0, CellClass::FormulaExternal);
    assert_eq!(m["G2"], (CellClass::FormulaSelfContained, false));
    assert_eq!(
        m["D4"],
        (CellClass::FormulaSelfContained, false),
        "empty cache is flagged"
    );
    assert_eq!(m["B5"].0, CellClass::Constant);
    // Formula texts: unshared, names substituted.
    assert_eq!(
        f.cell(2, "C3").formula.as_deref(),
        Some("'2. Модель'!$B$2*2")
    );
    assert_eq!(
        f.cell(2, "C4").formula.as_deref(),
        Some("'2. Модель'!$B$2*2")
    );
    assert_eq!(f.cell(2, "D3").formula.as_deref(), Some("Закрытый!$A$1*2"));
    assert_eq!(
        f.cell(2, "D2").formula.as_deref(),
        Some("VLOOKUP(B2,Нормативы!$A$1:$B$3,2,0)")
    );
    assert_eq!(f.cell(2, "B2").formula, None);
    // Value types come from the cached value.
    assert_eq!(f.cell(2, "D2").value_type, ValueType::Text);
    assert_eq!(f.cell(2, "E2").value_type, ValueType::Number);
    assert_eq!(f.cell(2, "B5").value_type, ValueType::Bool);
    assert_eq!(f.cell(1, "A5").value_type, ValueType::Bool);
    assert_eq!(f.cell(1, "A1").value_type, ValueType::Text);
    // The output is reproducible.
    let again = build_export_template(&f.path, &KEPT).unwrap();
    assert_eq!(again.parts, f.template.parts);
    assert_eq!(again.to_xlsx().unwrap(), f.template.to_xlsx().unwrap());
}

#[test]
fn contents_block_is_cleared_and_marked() {
    let f = fixture();
    let i = f.instruction();
    for addr in ["A21", "B21", "A22", "A177"] {
        let xml = cell_xml(&i, addr);
        assert!(
            xml.ends_with("/>") && !xml.contains("<v>") && !xml.contains("<is>"),
            "{xml}"
        );
        assert!(f.cell(0, addr).blanked, "{addr}");
    }
    assert_eq!(f.cell(0, "B21").class, CellClass::FormulaDerived);
    assert!(i.contains(r#"<c r="A21" s="3"/>"#), "style survives");
    assert!(!i.contains("Описание закрытого листа") && !i.contains("Закр"));
}

#[test]
fn contents_block_that_names_no_removed_sheet_fails_the_build() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mini.xlsx");
    std::fs::write(&path, build_zip(false)).unwrap();
    let err = build_export_template(&path, &KEPT).unwrap_err();
    assert!(err.to_string().contains("cleared block"), "{err}");
}

#[test]
fn manifest_marks_blanked_cells_and_scrub_rules_roundtrip() {
    let f = fixture();
    let blanked: BTreeSet<_> = f.template.manifest.sheets[0]
        .cells
        .iter()
        .filter(|c| c.blanked)
        .map(|c| c.addr.as_str())
        .collect();
    assert_eq!(
        blanked,
        BTreeSet::from(["A5", "B5", "A21", "B21", "A22", "A177"])
    );
    assert!(
        f.template
            .manifest
            .sheets
            .iter()
            .skip(1)
            .flat_map(|s| &s.cells)
            .all(|c| !c.blanked)
    );
    // The rules survive serialisation and clean text the same way.
    let json = serde_json::to_string(&f.template.scrub).unwrap();
    let rules: catalog_import::export_template::ScrubRules = serde_json::from_str(&json).unwrap();
    assert_eq!(rules, f.template.scrub);
    assert_eq!(rules.removed_sheets, ["Закрытый", "Нормативы"]);
    for t in [&f.template.scrub, &rules] {
        assert_eq!(t.scrub_text("Закрытый"), "");
        assert_eq!(t.scrub_text(" Нормативы "), "");
        assert_eq!(t.scrub_text("см. Нормативы"), "см. Нормативы");
        assert_eq!(t.scrub_text("a http://x.gazprom-neft.local/p b"), "a  b");
        assert_eq!(t.scrub_text("2. Модель"), "2. Модель");
        // A multi-byte character right before the scheme must not panic.
        assert_eq!(t.scrub_text("см.«https://srv.local/x»"), "см.«");
        assert_eq!(t.scrub_text("сайт—https://x.local/q"), "сайт—");
    }
    assert_eq!(f.template.scrub_text("Закрытый"), "");
    // The manifest itself is serialisable for the catalog tables.
    let m: catalog_import::export_template::Manifest =
        serde_json::from_str(&serde_json::to_string(&f.template.manifest).unwrap()).unwrap();
    assert_eq!(m, f.template.manifest);
}

#[test]
fn template_accepts_any_sheet_slice_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mini.xlsx");
    std::fs::write(&path, build_zip(true)).unwrap();
    let names = ["0. Инструкция", "2. Модель"];
    let template = build_export_template(&path, &names).unwrap();
    let got: Vec<_> = template
        .manifest
        .sheets
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(got, names);
}

#[test]
fn template_without_model_sheet_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mini.xlsx");
    std::fs::write(&path, build_zip(true)).unwrap();
    let err = build_export_template(&path, &["0. Инструкция", "1. Паспорт"]).unwrap_err();
    assert!(err.to_string().contains("2. Модель"), "{err}");
}
