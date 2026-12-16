#!/usr/bin/env python3
"""Generate the small text-based PDF fixtures used by the import regression tests.

Uses only the Python standard library; the PDFs are committed so users never need this
script. Run from the repository root: python3 tests/support/make_pdf_fixtures.py
"""
from pathlib import Path

PAGE_W = 612
PAGE_H = 792
LEFT = 56
TOP = 744
LEADING = 15


def esc(text: str) -> str:
    out = []
    for ch in text:
        if ch in "\\()":
            out.append("\\" + ch)
        elif ord(ch) > 126:
            out.append("?")
        else:
            out.append(ch)
    return "".join(out)


def make_pdf(path: Path, pages: list[list[str]]):
    objects: list[bytes] = []

    def add(body: bytes) -> int:
        objects.append(body)
        return len(objects)

    catalog = add(b"")  # placeholder, filled after page count is known
    pages_obj = add(b"")
    font_regular = add(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
    )
    font_bold = add(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
    )
    page_ids = []
    for lines in pages:
        commands = ["BT"]
        y = TOP
        for line in lines:
            bold = line.startswith("# ")
            text = line[2:] if bold else line
            font = "F2" if bold else "F1"
            commands.append(f"/{font} 10 Tf")
            commands.append(f"1 0 0 1 {LEFT} {y} Tm")
            commands.append(f"({esc(text)}) Tj")
            y -= LEADING
        commands.append("ET")
        stream = "\n".join(commands).encode("ascii")
        content = add(
            b"<< /Length " + str(len(stream)).encode() + b" >>\nstream\n" + stream + b"\nendstream"
        )
        page = add(
            f"<< /Type /Page /Parent {pages_obj} 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] "
            f"/Resources << /Font << /F1 {font_regular} 0 R /F2 {font_bold} 0 R >> >> "
            f"/Contents {content} 0 R >>".encode()
        )
        page_ids.append(page)
    objects[catalog - 1] = f"<< /Type /Catalog /Pages {pages_obj} 0 R >>".encode()
    kids = " ".join(f"{p} 0 R" for p in page_ids)
    objects[pages_obj - 1] = f"<< /Type /Pages /Kids [{kids}] /Count {len(page_ids)} >>".encode()

    out = bytearray(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
    offsets = [0]
    for i, body in enumerate(objects, 1):
        offsets.append(len(out))
        out.extend(f"{i} 0 obj\n".encode())
        out.extend(body)
        out.extend(b"\nendobj\n")
    xref = len(out)
    out.extend(f"xref\n0 {len(objects) + 1}\n".encode())
    out.extend(b"0000000000 65535 f \n")
    for off in offsets[1:]:
        out.extend(f"{off:010d} 00000 n \n".encode())
    out.extend(
        f"trailer\n<< /Size {len(objects) + 1} /Root {catalog} 0 R >>\nstartxref\n{xref}\n%%EOF\n".encode()
    )
    path.write_bytes(out)


def main():
    root = Path(__file__).resolve().parents[1] / "fixtures"
    make_pdf(
        root / "pdf-formats.pdf",
        [
            [
                "# Design glossary",
                "",
                "Quill lattice: A grid that",
                "    aligns pen strokes.",
                "Example: Align each stroke to a grid point.",
                "Category: Drawing",
                "",
                "- Spline anchor - A point that",
                "    fixes the position of a curve.",
                "",
                "Inkwell",
                "    A reservoir that feeds a brush.",
                "",
                "Motion",
                "",
                "Easing curve is a function that controls acceleration.",
                "",
                "Stagger is a method of starting related animations at slightly different times.",
            ],
            [
                "Gear ratio",
                "",
                "A gear ratio is the relationship between the teeth of two gears.",
                "",
                "Paper guide: Aligns the paper.    Job status: Active",
                "",
                "Roller: A cylinder that feeds paper.",
            ],
        ],
    )
    make_pdf(
        root / "pdf-table.pdf",
        [
            [
                "Drawing",
                "",
                "Term                 Definition",
                "Quill lattice        A grid that aligns pen strokes.",
                "Ink gauge            A holder for an ink cartridge.",
                "Foil stamp           A reflective mark that catches light.",
            ]
        ],
    )
    print("Wrote PDF fixtures to", root)


if __name__ == "__main__":
    main()
