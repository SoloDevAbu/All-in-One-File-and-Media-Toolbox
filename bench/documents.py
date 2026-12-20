"""Release regressions for documents, including worker process lifetimes."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time
from zipfile import ZipFile, ZIP_DEFLATED

from media import run

parser = argparse.ArgumentParser()
parser.add_argument("binary")
parser.add_argument("report", type=Path)
parser.add_argument("--full", action="store_true")
args = parser.parse_args()
base = Path(__file__).resolve().parents[1]
worker = base / "src-tauri/runtime" / ("toolbox-documents.exe" if os.name == "nt" else "toolbox-documents")


def fixture(root, case):
    if case == "sheet-layout":
        (root / "source.csv").write_text("Name,Value,Details\nA,1,Sample\n", encoding="utf-8")
    elif case.startswith("pages"):
        pages = int(case[5:])
        with ZipFile(root / "source.docx", "w", ZIP_DEFLATED) as z:
            z.writestr("[Content_Types].xml", '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="xml" ContentType="application/xml"/><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>')
            z.writestr("_rels/.rels", '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>')
            with z.open("word/document.xml", "w") as f:
                f.write(b'<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>')
                for n in range(pages):
                    if n:
                        f.write(b'<w:p><w:r><w:br w:type="page"/></w:r></w:p>')
                    f.write(f'<w:p><w:r><w:t>Marker {n} বাংলা</w:t></w:r></w:p>'.encode())
                    for row in range(20):
                        f.write(f'<w:p><w:r><w:t>Field notes for project {n}, line {row} of the study.</w:t></w:r></w:p>'.encode())
                f.write(b'</w:body></w:document>')
    elif case.startswith("slides"):
        with ZipFile(root / "source.odp", "w", ZIP_DEFLATED) as z:
            with ZipFile(base / "src-tauri/target/test-slides.odp") as template:
                for entry in ("mimetype", "META-INF/manifest.xml"):
                    z.writestr(entry, template.read(entry))
                prefix = template.read("content.xml").decode().split("<draw:page")[0]
            body = "".join(f'<draw:page draw:name="Slide {i}"><draw:frame><draw:text-box><text:p>Marker {i} বাংলা</text:p></draw:text-box></draw:frame></draw:page>' for i in range(int(case[6:])))
            z.writestr("content.xml", prefix + body + "</office:presentation></office:body></office:document-content>")
    elif case.startswith("rows") or case == "cancel":
        with (root / "source.csv").open("w", encoding="utf-8") as f:
            for i in range(100000 if case == "cancel" else int(case[4:])):
                f.write(f"{i},North,বাংলা,{i*3}\n")
    else:
        (root / "source.txt").write_text("Field notes বাংলা हिंदी", encoding="utf-8")


def lifetime():
    with tempfile.TemporaryDirectory() as work:
        root = Path(work)
        src = root / "source.txt"
        src.write_text("Test")
        (root / "request.json").write_text(json.dumps(dict(source=str(src), kind="txt", edit={}, window={})))
        start = time.perf_counter()
        with subprocess.Popen([worker], cwd=root) as child:
            # Worker creates out/ after validating the request and writes its
            # response immediately before exit. Sampling may miss short phases.
            while not (root / "out").is_dir() and child.poll() is None:
                time.sleep(.0005)
            ready = time.perf_counter()
            while not (root / "response.json").exists() and child.poll() is None:
                time.sleep(.0005)
            response = time.perf_counter()
            assert child.wait(timeout=10) == 0
            elapsed = time.perf_counter() - response
            assert "preview" in json.loads((root / "response.json").read_bytes())
            return dict(startup_ms=(ready-start)*1000, shutdown_ms=elapsed*1000, worker_bytes=worker.stat().st_size)


results = {"engine": lifetime()}
cases = ["pages100", "rows100000", "slides300", "cancel", "100", "repeat"]
if args.full:
    cases.extend(["pages500", "pages1000", "rows1000000", "slides600", "1000"])
if os.getenv("TOOLBOX_OFFICE"):
    cases.extend(["layout","sheet-layout"])
    folder = Path(os.environ["TOOLBOX_OFFICE"]).resolve().parent
    if folder.name == "program":
        results["engine"]["office_installed_bytes"] = sum(f.stat().st_size for f in folder.parent.rglob("*") if f.is_file() and not f.is_symlink())
else:
    results["engine"]["office_installed_bytes"] = None
for case in cases:
    results[case] = run(args.binary, case, fixture)
    if results[case]["peak_mib"] > 1536 or results[case]["peak_staging_bytes"] > 1024**3:
        raise RuntimeError("Document resource limit exceeded")
    print("Documents", case, json.dumps(results[case]), flush=True)
    args.report.write_text(json.dumps(results, indent=2) + "\n")
print("::notice::Documents", json.dumps(results))
