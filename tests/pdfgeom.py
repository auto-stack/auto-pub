# PDF 几何与文本核对：python tests/pdfgeom.py < in.pdf > out.json
# 输出每页的宽高（pt）、按基线聚合的文本行及其左缘，用于区分单栏与多栏版式。
import hashlib
import json
import sys

import pypdfium2 as pdfium


def lines_of(page):
    text = page.get_textpage()
    count = text.count_chars()
    rows = {}
    for index in range(count):
        char = text.get_text_range(index, 1)
        if not char or char.isspace():
            continue
        left, bottom, right, top = text.get_charbox(index)
        # 以行高的中点聚类成同一行。
        key = round(((bottom + top) / 2) / 4)
        rows.setdefault(key, []).append((left, right, char))
    lines = []
    for key in sorted(rows, reverse=True):
        chars = sorted(rows[key])
        lines.append({"x": round(chars[0][0], 2), "right": round(max(c[1] for c in chars), 2),
                      "text": "".join(c[2] for c in chars)})
    return lines


def main():
    data = sys.stdin.buffer.read()
    pdf = pdfium.PdfDocument(data)
    pages = []
    for number in range(len(pdf)):
        page = pdf[number]
        width, height = page.get_size()
        lines = lines_of(page)
        # 右半栏起始的行：左缘在页面中线以右，且不是居中短行。
        right = [l for l in lines if l["x"] > width * 0.5 and (l["right"] - l["x"]) > width * 0.25]
        left = [l for l in lines if l["x"] <= width * 0.25 and (l["right"] - l["x"]) > width * 0.25]
        pages.append({"number": number + 1, "width": round(width, 2), "height": round(height, 2),
                      "leftColumnLines": len(left), "rightColumnLines": len(right),
                      "text": "\n".join(l["text"] for l in lines)})
    json.dump({"sha256": hashlib.sha256(data).hexdigest(), "pages": pages}, sys.stdout, ensure_ascii=False)


if __name__ == "__main__":
    main()
