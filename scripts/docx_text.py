"""Prints the text of a Word (.docx) file's longest paragraph: the description in the
Espacenet "Description" download (the other paragraphs are notices). Line breaks inside it
are kept. Standard library only. Usage: python3 -I scripts/docx_text.py FILE.docx"""
import sys
import xml.etree.ElementTree as ET
import zipfile

W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
root = ET.fromstring(zipfile.ZipFile(sys.argv[1]).read("word/document.xml"))


def text(el):
    out = []
    for n in el.iter():
        if n.tag == W + "t":
            out.append(n.text or "")
        elif n.tag in (W + "br", W + "cr"):
            out.append("\n")
        elif n.tag == W + "tab":
            out.append(" ")
    return "".join(out)


paras = [text(p) for p in root.find(W + "body") if p.tag == W + "p"]
print(max(paras, key=lambda t: len(t.split())))
