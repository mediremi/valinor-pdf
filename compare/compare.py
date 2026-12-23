#!/usr/bin/env python3
"""Compares valinor-pdf with Poppler and qpdf on PDFs that are made up, given, or damaged.

    cargo build --release
    python3 -I compare/compare.py --seconds 60 --seed 1 [folders of PDFs]

It needs `pdfinfo`, `pdftotext` and `qpdf`, which nothing else here does. The
same seed and folders give the same files in the same order; how many of them
fit in the time depends on the computer.

It fails if valinor-pdf crashes, runs out of time or memory, writes something
broken, gives pages in another order than Poppler or a range of other pages than
those asked for, or misreads a PDF that was made up here. Any other difference is
counted, by kind, and `--keep` saves the files. Poppler and qpdf are something to
compare with, not what's right.
"""

import argparse
import collections
import concurrent.futures
import difflib
import itertools
import os
import pathlib
import random
import re
import subprocess
import sys
import tempfile
import time
import zlib

PROTECTED, UNREADABLE, OUT_OF_MEMORY = 3, 4, 5
TIMEOUT = 20
# What a range of pages must not have, some of it from the PDFs made up here
MORE_THAN_PAGES = rb"stream\nan attached file|app\.alert|an outline|/Type /(Action|Catalog\s.*/OpenAction|EmbeddedFile|Filespec|Metadata|Outlines)\b|/S /(JavaScript|Launch|URI)\b"
# What a font, an image or a layer can be named, though it's a key that says what
# something is, or where there's something to leave out
NAMES = "A AA AF EF F JS JavaScript Length Metadata Names Next OC S Type".split()
# Drawn by the notes that show, by those that don't, and in a layer that doesn't
SHOWN, HIDDEN, LAYERED = "0 0 11 11 re f", "0 0 13 13 re f", "0 0 17 17 re f"
WORDS = "acuerdo actor audiencia artículo demanda expediente fracción juicio notifíquese oficio pagaré resolución sentencia término tribunal vista".split()


# Made up PDFs


class MadeUp:
    """A PDF, and what's in it."""

    def __init__(self):
        self.pdf = b""
        self.protected = False
        # Whether qpdf would put its tree right
        self.is_whole = True
        # Whether a page is lost and the counts are wrong, so that it could have
        # been a list of others
        self.is_unclear = False
        # For each page, its words, or `None` if it's lost, and what else it has
        self.pages = []
        self.notes = []
        # And whether it has its image
        self.images = []


def made_up(random):
    made, objects = MadeUp(), {}
    count = random.choice([1, 1, 2, 3, 8, 40])
    catalog, tree, font, info, layer = 1, 2, 3, 4, 5
    number = itertools.count(6)
    kids = []
    shared = random.random() < 0.3
    images = {}
    font_name = random.choice(["F1", "F1", *NAMES])
    layer_name = random.choice(["L1", *NAMES])
    # Any page can use the font's and the layer's names, and `/OC` to say that
    # it's in one, and would keep an image with the same
    names = [name for name in random.sample(NAMES, len(NAMES)) if name not in ("OC", font_name, layer_name)]
    names = names if random.random() < 0.3 else []
    damage, lost_page = random.random() < 0.2, False
    for index in range(count):
        words = [random.choice(WORDS) for _ in range(random.choice([0, 5, 30, 150]))]
        lines = [words[i : i + 8] for i in range(0, len(words), 8)]
        text = " ".join(f"0 -14 Td ({' '.join(line)}) Tj" for line in lines)
        name = f"/{names.pop()}" if names else f"/Im{index}"
        image = next(number)
        images[name] = image
        objects[image] = stream(
            random,
            random.randbytes(3000),
            b"/Type /XObject /Subtype /Image /Width 50 /Height 20 /BitsPerComponent 8 /ColorSpace /DeviceRGB",
        )
        draw, form = f"{name} Do", None
        # In a form that takes the image from the page, as it has none itself
        if random.random() < 0.2:
            form = next(number)
            objects[form] = stream(random, draw.encode(), b"/Type /XObject /Subtype /Form /BBox [0 0 1 1]")
            images[f"/Fx{index}"], draw = form, f"/Fx{index} Do"
        draw = f"q 40 0 0 40 500 40 cm {draw} Q"
        if words:
            draw += f" BT /{font_name} 11 Tf 60 750 Td {text} ET"
        if words and random.random() < 0.2:
            draw += f" /OC /{layer_name} BDC BT /{font_name} 9 Tf 60 30 Td (oculto) Tj ET {LAYERED} EMC"
        content = next(number)
        objects[content] = stream(random, draw.encode("cp1252"))
        page = next(number)
        kids.append(page)
        own = f"{name} {image} 0 R" + (f" /Fx{index} {form} 0 R" if form else "")
        resources = f"/Resources << {common(font_name, font, layer_name, layer)} /XObject << {own} >> >>"
        action = "/AA << /O << /S /JavaScript /JS (app.alert\\(1\\)) >> >>" if random.random() < 0.2 else ""
        notes = [random.choice(["", "/F 4", "/F 2", "/F 32", f"/OC {layer} 0 R"]) for _ in range(random.choice([0, 0, 1, 3]))]
        annotations = []
        # Not those that are hidden, or in a layer that is
        seen = ("", "/F 4")
        for note in notes:
            look = next(number)
            drawing = SHOWN if note in seen else HIDDEN
            objects[look] = stream(random, drawing.encode(), b"/Type /XObject /Subtype /Form /BBox [0 0 20 20]")
            annotations.append(f"<< /Type /Annot /Subtype /Stamp /Rect [9 9 29 29] {note} /AP << /N {look} 0 R >> >>")
        made.notes.append(sum(note in seen for note in notes))
        objects[page] = (
            f"<< /Type /Page /Parent PARENT /Contents {content} 0 R /Annots [{' '.join(annotations)}] "
            f"{'' if shared else resources} {action} >>"
        )
        made.images.append(True)
        # What a page can lose, after which it's not a blank one
        if damage and random.random() < 0.3:
            lose = random.choice([page, content, "noise", *([] if words else [image])])
            if lose == "noise":
                objects[content] = b"<< /Filter /FlateDecode /Length 90 >>\nstream\n%s\nendstream" % (b"\xff" * 90)
            else:
                del objects[lose]
                lost_page = lost_page or lose == page
            # A page with a stamp still shows something without its image
            keeps_a_note = lose == image and made.notes[-1] > 0
            made.images[-1] = lose != image
            made.is_whole, words = False, [] if keeps_a_note else None
        made.pages.append(words)
    top = " ".join(f"{name} {image} 0 R" for name, image in images.items())
    inherited = (
        f"/MediaBox [0 0 612 792] /Resources << {common(font_name, font, layer_name, layer)} /XObject << {top} >> >>"
    )
    wrong = random.random() < 0.2

    def said(count):
        """What a node says that it has, which can be wrong."""
        if wrong and random.random() < 0.7:
            made.is_whole, made.is_unclear = False, lost_page
            return random.choice([-1, 0, count - 1, count + 1, count + 7, 1_000_000])
        return count

    # A tree of pages in groups, or a flat one
    if count > 3 and random.random() < 0.5:
        groups = []
        for start in range(0, count, 3):
            group = next(number)
            members = kids[start : start + 3]
            for page in members:
                if page in objects:
                    objects[page] = objects[page].replace("PARENT", f"{group} 0 R")
            objects[group] = f"<< /Type /Pages /Parent {tree} 0 R /Count {said(len(members))} /Kids [{refs(members)}] >>"
            groups.append(group)
        kids = groups
    objects = {n: o.replace("PARENT", f"{tree} 0 R") if isinstance(o, str) else o for n, o in objects.items()}
    objects[tree] = f"<< /Type /Pages /Count {said(count)} /Kids [{refs(kids)}] {inherited} >>"
    if random.random() < 0.1:
        deleted = next(number)
        objects[deleted] = f"<< /Type /Page /Parent {tree} 0 R /MediaBox [0 0 9 9] >>"
    outline, file, spec = next(number), next(number), next(number)
    objects[file] = stream(random, b"an attached file " * 50, b"/Type /EmbeddedFile")
    objects[spec] = f"<< /Type /Filespec /F (a.txt) /EF << /F {file} 0 R >> >>"
    objects[outline] = "<< /Type /Outlines /Count 0 /Title (an outline) >>"
    objects[layer] = "<< /Type /OCG /Name (a layer) /Usage << /CreatorInfo << /Creator (its author) >> >> >>"
    objects[catalog] = (
        f"<< /Type /Catalog /Pages {tree} 0 R /Outlines {outline} 0 R "
        f"/OCProperties << /OCGs [{layer} 0 R] /D << /OFF [{layer} 0 R] >> >> "
        f"/Names << /EmbeddedFiles << /Names [(a.txt) {spec} 0 R] >> >> "
        "/OpenAction << /S /JavaScript /JS (app.alert\\(2\\)) >> >>"
    )
    objects[font] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
    objects[info] = "<< /Title (a title) >>"
    trailer = ""
    # For a certificate, or in a way that nobody knows
    if random.random() < 0.05:
        made.protected = True
        handler = random.choice(["/Adobe.PubSec /SubFilter /adbe.pkcs7.s5 /V 4 /R 4", "/Another /V 1", "/Standard /V 9 /R 9"])
        trailer = f"/ID [(a) (a)] /Encrypt << /Filter {handler} /O ({'o' * 32}) /U ({'u' * 32}) /P -4 >>"
    made.pdf = written(objects, trailer)
    return made


def common(font_name, font, layer_name, layer):
    """The resources that every page has."""
    return f"/Font << /{font_name} {font} 0 R >> /Properties << /{layer_name} {layer} 0 R >>"


def refs(numbers):
    return " ".join(f"{number} 0 R" for number in numbers)


def stream(random, data, entries=b""):
    filters = []
    for _ in range(random.choice([0, 1, 1, 2])):
        kind = random.choice(["FlateDecode", "FlateDecode", "ASCIIHexDecode"])
        data = zlib.compress(data) if kind == "FlateDecode" else data.hex().encode() + b">"
        filters.insert(0, "/" + kind)
    filters = f"/Filter [{' '.join(filters)}]".encode() if filters else b""
    return b"<< %s %s /Length %d >>\nstream\n%s\nendstream" % (entries, filters, len(data), data)


def written(objects, trailer):
    out, offsets = b"%PDF-1.7\n", {}
    for number, content in sorted(objects.items()):
        offsets[number] = len(out)
        content = content if isinstance(content, bytes) else content.encode("cp1252")
        out += b"%d 0 obj\n%s\nendobj\n" % (number, content)
    start, size = len(out), max(objects) + 1
    out += b"xref\n0 %d\n0000000000 65535 f \n" % size
    for number in range(1, size):
        out += b"%010d 00000 n \n" % offsets[number] if number in offsets else b"0000000000 00000 f \n"
    trailer = b"trailer\n<< /Root 1 0 R /Info 4 0 R /Size %d %s >>" % (size, trailer.encode())
    return out + trailer + b"\nstartxref\n%d\n%%%%EOF\n" % start


def rewritten(random, pdf, folder, options=None):
    """The same PDF as qpdf writes it in other ways, encrypted among them."""
    options = options or random.choice(
        [
            ["--object-streams=generate"],
            ["--object-streams=generate", "--linearize"],
            ["--encrypt", "", "owner", "256", "--"],
            ["--encrypt", "", "owner", "128", "--use-aes=y", "--"],
            ["--allow-weak-crypto", "--encrypt", "", "owner", "128", "--use-aes=n", "--"],
            ["--allow-weak-crypto", "--encrypt", "", "owner", "40", "--"],
            ["--encrypt", "user", "owner", "256", "--"],
        ]
    )
    before, after = folder / "before.pdf", folder / "after.pdf"
    before.write_bytes(pdf)
    run(["qpdf", "--static-id", *options, str(before), str(after)])
    return after.read_bytes(), "user" in options


def misread(ours, made, pages, folder, random):
    """What's wrong in how we read a PDF that was made up."""
    if made.protected:
        return [] if pages is None and ours.range(made.pdf, 1, 1)[0] == PROTECTED else ["it's protected"]
    if all(page is None for page in made.pages):
        return [] if pages is None else ["it has lost its pages"]
    if made.is_unclear and pages is None:
        return []
    if (pages and [words(page) for page in pages]) != [words(" ".join(page or [])) for page in made.pages]:
        return ["a made up PDF is misread"]
    first = random.randrange(1, len(made.pages) + 1)
    last = min(len(made.pages), first + random.choice([0, 0, 1, 4]))
    status, out = ours.range(made.pdf, first, last)
    if None in made.pages[first - 1 : last]:
        return [] if status == UNREADABLE else ["a range has a page that's lost"]
    if status != 0:
        return [f"a range of a made up PDF: status {status}"]
    _, read = ours.pages(out)
    if (read and [words(page) for page in read]) != [words(" ".join(page)) for page in made.pages[first - 1 : last]]:
        return ["a range of a made up PDF is misread"]
    path = folder / "range.pdf"
    path.write_bytes(out)
    _, plain, _ = run(["qpdf", "--qdf", "--object-streams=disable", str(path), "-"])
    found = []
    # Each page draws an image of its own
    if len(re.findall(rb"/Subtype /Image\b", plain)) != sum(made.images[first - 1 : last]):
        found.append("a range has other images than its pages")
    if any(made.pages[first - 1 : last]) and b"/Subtype /Type1" not in plain:
        found.append("a range has lost its font")
    if plain.count(SHOWN.encode()) != sum(made.notes[first - 1 : last]) or HIDDEN.encode() in plain:
        found.append("a range has other notes than those that show")
    if b"its author" in plain:
        found.append("a range says who made a layer")
    if LAYERED.encode() in plain and not re.search(rb"/OFF \[\s*\d+ 0 R", plain):
        found.append("a range shows a hidden layer")
    return found


# Damage


def damaged(random, pdf, other):
    """`pdf` with a kind of damage that real files have, or that an attacker would try."""
    pdf = bytearray(pdf)

    def replace(pattern, value, most=1):
        found = list(re.finditer(pattern, bytes(pdf)))
        for match in sorted(random.sample(found, min(len(found), most)), key=lambda m: -m.start()):
            pdf[match.start(1) : match.end(1)] = value(match)

    def number(_match):
        return random.choice([b"0", b"-1", b"7", b"65535", b"2147483647", b"4294967296", b"9" * 20, b"0.5"])

    def nearby(match):
        return b"%0*d" % (len(match.group(1)), max(0, int(match.group(1)) + random.choice([-30, -1, 1, 2, 30])))

    def at():
        return random.randrange(len(pdf))

    def shift_everything():
        pdf[:0] = random.choice([b"\n", b"junk\r\n" * 3])

    def offsets():
        replace(rb"(\d{10}) \d{5} n", nearby, random.choice([1, 5, 10_000]))

    def startxref():
        replace(rb"startxref\s+(\d+)", nearby)

    def bytes_():
        for _ in range(random.choice([1, 10, 100])):
            pdf[at()] = random.randrange(256)

    def cut():
        del pdf[at() :]

    def lose():
        start = at()
        del pdf[start : start + random.randrange(1, 3000)]

    def repeat():
        start = at()
        pdf[start:start] = pdf[start : start + random.randrange(1, 3000)] * random.choice([1, 20])

    def splice():
        pdf[at() :] = other[random.randrange(len(other)) :]

    def line_ends():
        replace(rb"stream(\r\n|\n)", lambda _: random.choice([b"\r", b" \n", b"\r\n", b""]), 10_000)

    def names():
        found = re.findall(rb"/[A-Za-z0-9]{2,14}", bytes(pdf)) or [b"/X"]
        replace(rb"(/[A-Za-z0-9]{2,14})", lambda _: random.choice(found), random.choice([1, 5]))

    def nesting():
        replace(rb"(<<)", lambda _: b"[" * random.choice([100, 100_000]))

    def loop():
        replace(rb"(\d+) 0 R", lambda _: b"%d" % random.randrange(1, 9), random.choice([1, 5]))

    kinds = {
        "offsets": offsets,
        "start of the table": startxref,
        "all moved": shift_everything,
        "stream lengths": lambda: replace(rb"/Length (\d+)", nearby, random.choice([1, 100])),
        "numbers": lambda: replace(rb"(?<![\d.])(\d{1,6})(?![\d.])", number, random.choice([1, 4, 20])),
        "object numbers": lambda: replace(rb"(\d+) 0 obj", number),
        "references": loop,
        "page count": lambda: replace(rb"/Count (\d+)", number),
        "names": names,
        "line ends": line_ends,
        "end of an object": lambda: replace(rb"(endobj|endstream|trailer|xref)", lambda _: b"", 3),
        "nesting": nesting,
        "bytes": bytes_,
        "cut short": cut,
        "a part lost": lose,
        "a part repeated": repeat,
        "two files joined": splice,
    }
    kind = random.choice(list(kinds))
    kinds[kind]()
    return bytes(pdf), kind


# Running the programs


def run(command, pdf=None, limit=TIMEOUT):
    """The program's exit status (`None` if it's stopped) and its output."""
    # A program that's stopped is stopped with what started it, and `ulimit`
    # stops it if this script is
    command = ["/bin/sh", "-c", f'ulimit -t {limit}; exec "$0" "$@"', *command]
    try:
        done = subprocess.run(command, input=pdf, stdin=None if pdf is not None else subprocess.DEVNULL, capture_output=True, timeout=limit)
    except subprocess.TimeoutExpired:
        return None, b"", b""
    return done.returncode, done.stdout, done.stderr


class Ours:
    def __init__(self, program):
        self.program = program

    def pages(self, pdf):
        status, out, _ = run([self.program, "pages"], pdf)
        return (status, unframed(out)) if status == 0 else (status, None)

    def range(self, pdf, first, last):
        status, out, _ = run([self.program, "range", str(first), str(last)], pdf)
        return status, out


def unframed(out):
    """The pages in what `valinor-pdf pages` writes, or `None` if it's broken."""
    count, at, pages = int.from_bytes(out[:4], "big"), 4, []
    for _ in range(count):
        size = int.from_bytes(out[at : at + 4], "big")
        page = out[at + 4 : at + 4 + size]
        if len(out) < at + 4 + size:
            return None
        pages.append(page.decode())
        at += 4 + size
    return pages if at == len(out) and pages else None


def poppler_pages(path):
    """What Poppler makes of a PDF: "protected", "unreadable", "stopped" or its pages."""
    status, out, err = run(["pdfinfo", str(path)])
    if status is None:
        return "stopped"
    count = re.search(rb"^Pages: +(\d+)", out, re.M)
    if status != 0 or not count or int(count[1]) == 0:
        return "protected" if b"Incorrect password" in err else "unreadable"
    status, out, _ = run(["pdftotext", "-q", "-enc", "UTF-8", str(path), "-"])
    if status is None:
        return "stopped"
    pages = out.decode(errors="replace").split("\f")[:-1]
    return pages if status == 0 and len(pages) == int(count[1]) else "unreadable"


# Comparing


def words(text):
    return re.findall(r"[^\W_]+", text.lower())


def in_common(ours, theirs):
    """How much of `theirs` is in `ours`, and how much of it in the same order."""
    count = sum((collections.Counter(ours) & collections.Counter(theirs)).values())
    if len(theirs) > 3000 or len(ours) > 6000:
        return count / len(theirs), None
    blocks = difflib.SequenceMatcher(None, theirs, ours, autojunk=False).get_matching_blocks()
    return count / len(theirs), sum(block.size for block in blocks) / len(theirs)


def misplaced(ours, theirs):
    """Which of the pages say what another of `theirs` does, rather than what the
    one with the same number does."""

    def alike(a, b):
        return difflib.SequenceMatcher(None, a, b, autojunk=False).ratio()

    # Enough of a long document to tell, as each page can be compared with all
    ours, theirs = ([words(page)[:300] for page in pages[:40]] for pages in (ours, theirs))
    found = []
    for index, (mine, same) in enumerate(zip(ours, theirs)):
        # A few words can be on any page
        if len(mine) < 5 or mine == same:
            continue
        others = theirs[:index] + theirs[index + 1 :]
        # Pages that are damaged, or that say nearly the same, are a little like others
        if max((alike(mine, other) for other in others), default=0) > max(0.8, alike(mine, same) + 0.2):
            found.append(index + 1)
    return found


def compare(ours, pdf, folder, random):
    """The kinds of difference, and those that are failures."""
    differences, failures = [], []
    path = folder / "compared.pdf"
    path.write_bytes(pdf)

    status, pages = ours.pages(pdf)
    if status not in (0, PROTECTED, UNREADABLE):
        failures.append(f"pages: status {status}")
        return differences, failures, None
    if status == 0 and pages is None:
        failures.append("pages: broken output")
        return differences, failures, None

    theirs = poppler_pages(path)
    said = {0: "opened", PROTECTED: "protected", UNREADABLE: "unreadable"}[status]
    they_said = theirs if isinstance(theirs, str) else "opened"
    if said != they_said:
        about = ""
        if they_said == "opened":
            about = " (with text)" if any(words(page) for page in theirs) else " (without text)"
        elif said == "opened":
            about = " (with text)" if any(words(page) for page in pages) else " (without text)"
        differences.append(f"open: {said} by us, {they_said} by Poppler{about}")
    elif said == "opened" and len(pages) != len(theirs):
        # A page with another's number is the worst that could happen, so when
        # the other two agree on how many there are, that's how many. But they
        # leave out a page that's lost, and here it keeps its place, blank, so
        # that those after it have the numbers that the document gives them.
        # They also stop at the number that the list of pages gives, though it can
        # have more, and those before have the same numbers for all.
        mine, others = ([words(page) for page in of] for of in (pages, theirs))
        is_more = len(pages) > len(theirs)
        # Any of them can be blank for being damaged, or have lost a part
        def is_same(a, b):
            if not a or not b or a == b:
                return True
            share, order = in_common(a, b)
            return (share if order is None else order) >= 0.6

        # One can have lost more. With another's number, all after it would too.
        goes_on = is_more and sum(not same for same in map(is_same, mine, others)) <= (len(others) > 3)
        left = iter(mine)
        keeps_a_place = is_more and all(any(is_same(a, b) for a in left) for b in others)
        status, count, _ = run(["qpdf", "--show-npages", str(path)])
        agreed = status in (0, 3) and int(count) == len(theirs) and not keeps_a_place and not goes_on
        if agreed:
            failures.append(f"pages: {len(pages)}, and {len(theirs)} for Poppler and qpdf")
        else:
            differences.append("pages: another number than Poppler's" + (", which are the first" if goes_on else ", for one that's lost" if keeps_a_place else ""))
    elif said == "opened":
        mine, others = words(" ".join(pages)), words(" ".join(theirs))
        if len(others) >= 10:
            share, order = in_common(mine, others)
            if share < 0.9:
                differences.append("text: under 90% of Poppler's words")
            elif order is not None and order < 0.8:
                differences.append("text: the words, in another order")
        if len(mine) >= 10 and len(mine) > 1.2 * len(others):
            differences.append("text: over 20% more words than Poppler")
        # Where the damage gives a page another's number, or has a page twice,
        # one can be somewhere else than for Poppler
        if len(moved := misplaced(pages, theirs)) > 1:
            failures.append(f"pages: {len(moved)} are other pages than Poppler's")

    if status == 0:
        first = random.randrange(1, len(pages) + 1)
        last = min(len(pages), first + random.choice([0, 0, 1, 4]))
        differences_in_range(ours, pdf, path, pages, first, last, folder, differences, failures)
    return differences, failures, pages


def differences_in_range(ours, pdf, path, pages, first, last, folder, differences, failures):
    status, made = ours.range(pdf, first, last)
    if status not in (0, PROTECTED, UNREADABLE):
        failures.append(f"range: status {status}")
        return
    theirs = folder / "theirs.pdf"
    their_status, _, _ = run(["qpdf", "--decrypt", "--empty", "--pages", str(path), f"{first}-{last}", "--", str(theirs)])
    they_made = their_status in (0, 3)
    if status != 0:
        if they_made:
            differences.append("range: only qpdf makes it")
        return
    if not they_made:
        differences.append("range: only we make it")

    mine = folder / "ours.pdf"
    mine.write_bytes(made)
    # 3 is that it put something right, which for a file that we made is an error
    status, plain, _ = run(["qpdf", "--qdf", "--object-streams=disable", str(mine), "-"])
    if status != 0:
        differences.append("range: qpdf finds something wrong in ours")
    # A damaged image can have any other part of the file in it
    # and so can what the damage says is a page's content
    for content in re.findall(rb"/Contents (\d+) 0 R", plain):
        plain = re.sub(rb"(\n%s 0 obj\n<<.*?\nstream\n).*?(?=\nendstream)" % content, rb"\1", plain, count=1, flags=re.S)
    if re.search(MORE_THAN_PAGES, re.sub(rb"(\nstream\n.{,20}).*?\nendstream", rb"\1", plain, flags=re.S)):
        failures.append("range: it has more than pages")

    again_status, again = ours.pages(made)
    if again_status != 0 or again is None or len(again) != last - first + 1:
        failures.append(f"range: we read it as {again_status}")
        return
    before, after = words(" ".join(pages[first - 1 : last])), words(" ".join(again))
    if len(before) >= 10 and in_common(after, before)[0] < 0.98:
        differences.append("range: we read less of it than of the whole")
    # Put where they are in the whole
    if misplaced([""] * (first - 1) + again, pages):
        failures.append("range: it has other pages than those asked for")
    in_theirs = poppler_pages(mine)
    if isinstance(in_theirs, str) or len(in_theirs) != last - first + 1:
        differences.append("range: Poppler doesn't read ours")
    if they_made:
        if len(made) > 1.5 * theirs.stat().st_size + 10_000:
            differences.append("range: much bigger than qpdf's")
        of_theirs = poppler_pages(theirs)
        if not isinstance(in_theirs, str) and not isinstance(of_theirs, str):
            a, b = words(" ".join(in_theirs)), words(" ".join(of_theirs))
            # qpdf's doesn't say that a layer is hidden
            b = [word for word in b if word != "oculto"]
            if len(b) >= 10 and in_common(a, b)[0] < 0.98:
                differences.append("range: Poppler reads less of ours than of qpdf's")


# All of it


def one(seed, index, given, ours):
    """What's found with the file number `index`."""
    chance = random.Random(f"{seed} {index}")
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        made = None
        if index < len(given):
            pdf, kind = given[index].read_bytes(), "given"
        else:
            if given and chance.random() < 0.6:
                pdf = chance.choice(given).read_bytes()
            else:
                made = made_up(chance)
                if made.is_whole and not made.protected and chance.random() < 0.5:
                    made.pdf, made.protected = rewritten(chance, made.pdf, folder)
                pdf = made.pdf
            kind = "made up"
            if made is not None and made.is_whole and not made.protected and chance.random() < 0.1:
                # Its first page is written first, and its list of pages after it
                pdf, _ = rewritten(chance, made.pdf, folder, ["--linearize"])
                pdf, kind = pdf[: chance.randrange(len(pdf))], "linearized, cut short"
                made = None
            elif made is None or chance.random() < 0.6:
                other = chance.choice(given).read_bytes() if given else made_up(chance).pdf
                pdf, kind = damaged(chance, pdf, other)
                made = None
        differences, failures, pages = compare(ours, pdf, folder, chance)
        if made is not None and not failures:
            failures.extend(f"made up: {what}" for what in misread(ours, made, pages, folder, chance))
        return index, kind, pdf, differences, failures


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("folders", nargs="*", type=pathlib.Path, help="with PDFs to compare, and to damage")
    parser.add_argument("--program", default="target/release/valinor-pdf")
    parser.add_argument("--seconds", type=int, default=60)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--processes", type=int, default=4)
    parser.add_argument("--keep", type=pathlib.Path, help="a folder to save the files that differ in")
    options = parser.parse_args()

    for command in (["pdfinfo", "-v"], ["qpdf", "--version"]):
        done = subprocess.run(command, capture_output=True, text=True)
        print((done.stdout + done.stderr).splitlines()[0])
    given = sorted(path for folder in options.folders for path in folder.rglob("*.pdf") if path.stat().st_size > 0)
    ours = Ours(os.path.abspath(options.program))
    if options.keep:
        options.keep.mkdir(parents=True, exist_ok=True)

    start, done, failed = time.monotonic(), collections.Counter(), 0
    found = collections.defaultdict(collections.Counter)
    with concurrent.futures.ThreadPoolExecutor(options.processes) as pool:
        waiting = set()
        for index in itertools.count():
            if time.monotonic() - start > options.seconds:
                break
            waiting.add(pool.submit(one, options.seed, index, given, ours))
            if len(waiting) < 2 * options.processes:
                continue
            finished, waiting = concurrent.futures.wait(waiting, return_when=concurrent.futures.FIRST_COMPLETED)
            failed += report(finished, done, found, options.keep)
        failed += report(concurrent.futures.wait(waiting).done, done, found, options.keep)

    print(f"seed {options.seed}: {done['given']} given files, {done['made up']} made up, "
          f"{done.total() - done['given'] - done['made up']} damaged, {failed} failed")
    for difference, kinds in sorted(found.items(), key=lambda item: -item[1].total()):
        most = ", ".join(f"{kind} {count}" for kind, count in kinds.most_common(4))
        print(f"{kinds.total():6} {difference} ({most})")
    sys.exit(1 if failed else 0)


def report(finished, done, found, keep):
    failed = 0
    for future in finished:
        index, kind, pdf, differences, failures = future.result()
        done[kind] += 1
        for difference in differences:
            found[difference][kind] += 1
        for failure in failures:
            failed += 1
            print(f"FAILED file {index} ({kind}): {failure}")
        if keep and (differences or failures):
            about = re.sub(r"[^a-z0-9]+", "-", (failures + differences)[0].lower())[:60]
            (keep / f"{about}-{index}.pdf").write_bytes(pdf)
    return failed


if __name__ == "__main__":
    main()
