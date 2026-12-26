"""Sets contract.txt as a PDF file: python3 examples/contract/pdf.py web/public/nordic-buyout.pdf (needs reportlab)."""

import sys
from html import escape
from pathlib import Path

from reportlab.lib.styles import ParagraphStyle
from reportlab.platypus import PageBreak, Paragraph, SimpleDocTemplate

text = ParagraphStyle("text", fontName="Times-Roman", fontSize=11, leading=15, spaceAfter=7)
point = ParagraphStyle("point", text, leftIndent=24)
heading = ParagraphStyle("heading", text, fontName="Times-Bold", fontSize=13, spaceBefore=14, keepWithNext=True)


def number(canvas, _):
    canvas.setFont("Times-Roman", 9)
    canvas.drawCentredString(canvas._pagesize[0] / 2, 40, str(canvas.getPageNumber()))


story = []
for line in (Path(__file__).parent / "contract.txt").read_text().splitlines():
    if line == "---":
        story.append(PageBreak())
    elif line.startswith("# "):
        story.append(Paragraph(escape(line[2:]), heading))
    elif line:
        story.append(Paragraph(escape(line), point if line.startswith("(") else text))
document = SimpleDocTemplate(sys.argv[1], title="Agreement of a made-up fund", invariant=1)
document.build(story, onFirstPage=number, onLaterPages=number)
