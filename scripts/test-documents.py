"""Independent interoperability and offline safety checks. No test downloads."""
import json
import os
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
from zipfile import ZipFile

import msoffcrypto
from docx import Document
from openpyxl import Workbook, load_workbook
from pptx import Presentation

base = Path(__file__).resolve().parents[1]
binary = base / "src-tauri/runtime" / ("toolbox-documents.exe" if os.name == "nt" else "toolbox-documents")
office = os.getenv("TOOLBOX_OFFICE")
text = "Notes বাংলা हिंदी 日本語 & <test>"


def run(source, fmt, *, window=None, fails=False, **settings):
    work = folder / str(len(list(folder.iterdir())))
    work.mkdir()
    req = dict(source=str(source), kind=source.suffix[1:], office=office,
               edit=dict(format=fmt, **settings), window=window)
    (work / "request.json").write_text(json.dumps(req))
    subprocess.run([binary], cwd=work, timeout=60, check=True)
    reply = json.loads((work / "response.json").read_bytes())
    if fails:
        assert "error" in reply, reply
        assert not list((work / "out").glob("*"))
        return
    assert "error" not in reply, (source, fmt, reply)
    if window is not None:
        return reply["preview"]
    return sorted((work / "out").iterdir())


with TemporaryDirectory() as tmp:
    folder = Path(tmp).resolve()
    txt = folder / "source.txt"
    txt.write_text(text + "\nPage two\fPage three", encoding="utf-8")
    doc = run(txt, "docx")[0]
    parsed = Document(doc)
    assert parsed.paragraphs[0].text == text and len(parsed.paragraphs) == 4
    assert 'w:type="page"' in parsed.element.xml
    assert text in run(doc, "txt")[0].read_text(encoding="utf-8")
    parsed.paragraphs[0].runs[0].font.name = "MissingFontForToolboxTest"
    parsed.add_table(rows=1, cols=2).cell(0, 0).text = "Field"
    icon = base / "src-tauri/icons/icon.png"
    parsed.add_picture(str(icon))
    parsed.save(doc)
    assert run(doc, "tables")[0].read_bytes().startswith(b"Field,")
    assert run(doc, "images")[0].read_bytes() == icon.read_bytes()
    md = folder / "story.md"
    md.write_text("# Field notes\n\n**Bold** <script>bad()</script>\n\n![pixel](https://example.invalid/pixel)")
    markup = run(md, "html")[0].read_bytes()
    assert b"<strong>Bold</strong>" in markup and b"script" not in markup and b"https:" not in markup
    print("Editable Word, table rows, embedded image, inert HTML and Unicode passed", flush=True)

    xlsx = folder / "input.xlsx"
    workbook = Workbook()
    workbook.active.append(["Name", "Qty", "OK", "Double"])
    workbook.active.append([text, 72, True, "=B2*2"])
    workbook.create_sheet("Rates").append(["Rate", 3])
    workbook.save(xlsx)
    rate=run(xlsx,"csv",window={"sheet":1})["rows"][0]
    assert rate[0]=="Rate" and float(rate[1])==3
    sheets = run(xlsx, "xlsx", sheets=[])
    assert len(sheets) == 2
    check = load_workbook(sheets[0]).active
    assert [c.value for c in check[2]] == [text, 72, True, "=B2*2"]
    assert json.loads(run(xlsx, "json")[0].read_bytes())[0]["OK"] is True
    ods = run(xlsx, "ods")[0]
    assert run(ods, "csv", window={})["rows"][1][0] == text
    csv = folder / "data.csv"
    csv.write_bytes("skip\nname;value\nsample;=1+2".encode("utf-16"))
    data = run(csv, "tsv", skip=1, delimiter=";", encoding="utf-16le")[0]
    assert data.read_bytes().decode("utf-16").splitlines() == ["name\tvalue", "sample\t'=1+2"]
    print("Multi-sheet selection, types, arithmetic, ODS, delimited encoding and CSV injection passed", flush=True)

    slides = folder / "talk.pptx"
    deck = Presentation()
    slide = deck.slides.add_slide(deck.slide_layouts[0])
    slide.shapes.title.text = text
    slide.shapes.add_picture(str(icon), 0, 0)
    deck.save(slides)
    assert text in run(slides, "txt")[0].read_text(encoding="utf-8")
    assert run(slides, "images")[0].read_bytes() == icon.read_bytes()
    for source, fmt in [(doc, "txt"), (xlsx, "csv"), (slides, "txt")]:
        locked = folder / ("protected" + source.suffix)
        with source.open("rb") as original, locked.open("wb") as output:
            msoffcrypto.OfficeFile(original).encrypt("test fixture", output)
        with locked.open("rb") as protected:
            assert msoffcrypto.OfficeFile(protected).is_encrypted()
        run(locked, fmt, window={}, fails=True)
        run(locked, fmt, fails=True)
    print("Encrypted DOCX, XLSX and PPTX rejected for preview and export", flush=True)
    invalid = folder / "invalid.docx"
    for name, payload in [
        ("word/vbaProject.bin", "active"),
        ("word/_rels/a.rels", '<Relationship TargetMode="External" Target="file:///x"/>'),
        ("word/b.xml", "<!DOCTYPE root><root/>"),
        ("word/b.xml", "<root>" + "x" * 2_000_000 + "</root>"),
        ("word/c.xml", "<secret><encryption-data/></secret>"),
    ]:
        shutil.copy(doc, invalid)
        with ZipFile(invalid, "a", compression=8) as archive:
            archive.writestr(name, payload)
        run(invalid, "txt", fails=True)
    print("Slides, active content, decompression and protected-package checks passed", flush=True)
    if office:
        from pypdf import PdfReader
        rtf = folder / "draft.rtf"
        rtf.write_bytes(br"{\rtf1\ansi \b Sample\b0  paragraph}")
        assert "Sample" in Document(run(rtf, "docx")[0]).paragraphs[0].text
        for source in (doc, rtf, slides, txt, md, run(md, "html")[0], xlsx, ods):
            result = PdfReader(run(source, "pdf")[0])
            assert len(result.pages) and result.pages[0].extract_text().strip(), source
        for source, fmt in [(doc, "odt"), (doc, "doc"), (slides, "ppt"), (xlsx, "xls")]:
            subprocess.run([office, "-env:UserInstallation=" + (folder / "profile").as_uri(),
                            "--headless", "--convert-to", fmt, "--outdir", folder, source],
                           check=True, timeout=60)
            legacy = folder / (source.stem + "." + fmt)
            assert run(legacy, "txt" if fmt != "xls" else "csv", window={})["rows"]
            if fmt == "odt":
                converted = Document(run(legacy, "docx")[0])
                assert converted.tables and converted.inline_shapes
            assert PdfReader(run(legacy, "pdf")[0]).pages
        print("LibreOffice layout, font fallback, legacy formats, PDF text and ODT structure passed")
    else:
        run(doc, "pdf", fails=True)
        print("Missing-engine behavior passed. LibreOffice conversions skipped.")
