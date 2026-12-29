"""Looks at the two sample reports as a browser printed them (invented data): the internal one is marked on every page,
the customer's one names no AI tool, both run right to left, stay inside the page and hold their logos."""
import re, subprocess, sys
from pathlib import Path

folder, bad = Path(sys.argv[1]), []


def run(*a):
    return subprocess.run(a, capture_output=True, check=True, timeout=60).stdout.decode("utf-8", "replace")


def say(good, text):
    print(("ok   " if good else "BAD  ") + text)
    if not good:
        bad.append(text)


def has(word, text):  # Hebrew can come out in either order
    return word in text or word[::-1] in text


for name in ("sample-internal", "sample-customer"):
    pdf = str(folder / f"{name}.pdf")
    pages = re.findall(r'<page width="([\d.]+)" height="([\d.]+)">(.*?)</page>', run("pdftotext", "-bbox", pdf, "-"), re.S)
    print(f"== {name}: {len(pages)} pages of {pages[0][0]} x {pages[0][1]}")
    text = run("pdftotext", "-layout", pdf, "-")
    for i, ((w, h, body), t) in enumerate(zip(pages, text.split("\f")), 1):
        w, h = float(w), float(h)
        words = [(float(a), float(b), float(c), float(d), x) for a, b, c, d, x in re.findall(r'<word xMin="([-\d.]+)" yMin="([-\d.]+)" xMax="([-\d.]+)" yMax="([-\d.]+)">([^<]*)<', body)]
        say(len(words) > 5, f"page {i}: {len(words)} words")
        out = [x for x in words if x[0] < 0 or x[2] > w or x[1] < 0 or x[3] > h]
        say(not out, f"page {i}: everything inside the page {out[:3]}")
        if name == "sample-internal":
            say(has("פנימי", t), f"page {i}: marked as internal")
        at = lambda word: [x for x in words if x[4] in (word, word[::-1])]
        heads = [(a, b) for a in at("מצב") for b in at("שעות") if abs(a[1] - b[1]) < 3]
        if heads:
            say(all(a[0] > b[0] for a, b in heads), f"page {i}: the table runs right to left {[(round(a[0]), round(b[0])) for a, b in heads]}")
        right = sum(1 for x in words if (x[0] + x[2]) / 2 > w / 2)
        print(f"     page {i}: {right} of {len(words)} words in the right half")
    images = [l for l in run("pdfimages", "-list", pdf).splitlines()[2:] if l.split()[2] == "image"]
    say(len(images) >= 2, f"{len(images)} pictures (two logos)")
    if name == "sample-customer":
        found = sorted(set(re.findall(r"claude|codex|openai|anthropic|chatgpt|gemini|grok|token|\bapi\b|\bai\b", text, re.I)))
        say(not found, f"no name of an AI tool {found}")
        say(not has("פנימי", text) and not has("טוקנים", text), "no internal word")
        say(has("לתשלום", text), "the total to pay is there")
    print("---- first page\n" + text.split("\f")[0])

sys.exit(1 if bad else 0)
