#!/usr/bin/env python3
"""Compares valinor-pdf with Poppler and qpdf on PDFs that are made up, given, or damaged.

    cargo build --release
    python3 -I compare/compare.py --seconds 60 --seed 1 [folders of PDFs]

It needs `pdfinfo`, `pdftotext` and `qpdf`, which nothing else here does. The
same seed and folders give the same files in the same order; how many of them
fit in the time depends on the computer.

It fails if valinor-pdf crashes, runs out of time or memory, writes something
broken, or misreads a PDF that it was told the text of. Any other difference is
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
MORE_THAN_PAGES = rb"app\.alert|an attached file|an outline|/Type /(Action|Catalog\s.*/OpenAction|EmbeddedFile|Filespec|Metadata|Outlines)\b|/S /(JavaScript|Launch|URI)\b"
WORDS = "acuerdo actor audiencia artículo demanda expediente fracción juicio notifíquese oficio pagaré resolución sentencia término tribunal vista".split()


# Made up PDFs


def made_up(random):
    """A PDF, and the words of each of its pages."""
    pages, objects = [], {}
    count = random.choice([1, 1, 2, 3, 8, 40])
    catalog, tree, font, info = 1, 2, 3, 4
    number = itertools.count(5)
    kids = []
    shared = random.random() < 0.3
    images = {}
    for index in range(count):
        words = [random.choice(WORDS) for _ in range(random.choice([0, 5, 30, 150]))]
        lines = [words[i : i + 8] for i in range(0, len(words), 8)]
        text = " ".join(f"0 -14 Td ({' '.join(line)}) Tj" for line in lines)
        name = f"/Im{index}"
        image = next(number)
        images[name] = image
        objects[image] = stream(
            random,
            random.randbytes(3000),
            b"/Type /XObject /Subtype /Image /Width 50 /Height 20 /BitsPerComponent 8 /ColorSpace /DeviceRGB",
        )
        draw = f"q 40 0 0 40 500 40 cm {name} Do Q BT /F1 11 Tf 60 750 Td {text} ET"
        content = next(number)
        objects[content] = stream(random, draw.encode("cp1252"))
        page = next(number)
        kids.append(page)
        resources = f"/Resources << /Font << /F1 {font} 0 R >> /XObject << {name} {image} 0 R >> >>"
        action = "/AA << /O << /S /JavaScript /JS (app.alert\\(1\\)) >> >>" if random.random() < 0.2 else ""
        objects[page] = f"<< /Type /Page /Parent PARENT /Contents {content} 0 R {'' if shared else resources} {action} >>"
        pages.append(words)
    top = " ".join(f"{name} {image} 0 R" for name, image in images.items())
    inherited = f"/MediaBox [0 0 612 792] /Resources << /Font << /F1 {font} 0 R >> /XObject << {top} >> >>"
    # A tree of pages in groups, or a flat one
    if count > 3 and random.random() < 0.5:
        groups = []
        for start in range(0, count, 3):
            group = next(number)
            members = kids[start : start + 3]
            for page in members:
                objects[page] = objects[page].replace("PARENT", f"{group} 0 R")
            objects[group] = f"<< /Type /Pages /Parent {tree} 0 R /Count {len(members)} /Kids [{refs(members)}] >>"
            groups.append(group)
        kids = groups
    objects = {n: o.replace("PARENT", f"{tree} 0 R") if isinstance(o, str) else o for n, o in objects.items()}
    objects[tree] = f"<< /Type /Pages /Count {count} /Kids [{refs(kids)}] {inherited} >>"
    outline, file, spec = next(number), next(number), next(number)
    objects[file] = stream(random, b"an attached file " * 50, b"/Type /EmbeddedFile")
    objects[spec] = f"<< /Type /Filespec /F (a.txt) /EF << /F {file} 0 R >> >>"
    objects[outline] = "<< /Type /Outlines /Count 0 /Title (an outline) >>"
    objects[catalog] = (
        f"<< /Type /Catalog /Pages {tree} 0 R /Outlines {outline} 0 R "
        f"/Names << /EmbeddedFiles << /Names [(a.txt) {spec} 0 R] >> >> "
        "/OpenAction << /S /JavaScript /JS (app.alert\\(2\\)) >> >>"
    )
    objects[font] = "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
    objects[info] = "<< /Title (a title) >>"
    return written(objects), pages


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


def written(objects):
    out, offsets = b"%PDF-1.7\n", {}
    for number, content in sorted(objects.items()):
        offsets[number] = len(out)
        content = content if isinstance(content, bytes) else content.encode("cp1252")
        out += b"%d 0 obj\n%s\nendobj\n" % (number, content)
    start, size = len(out), max(objects) + 1
    out += b"xref\n0 %d\n0000000000 65535 f \n" % size
    for number in range(1, size):
        out += b"%010d 00000 n \n" % offsets[number] if number in offsets else b"0000000000 00000 f \n"
    return out + b"trailer\n<< /Root 1 0 R /Info 4 0 R /Size %d >>\nstartxref\n%d\n%%%%EOF\n" % (size, start)


def rewritten(random, pdf, folder):
    """The same PDF as qpdf writes it in other ways, encrypted among them."""
    options = random.choice(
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
        done = subprocess.run(command, input=pdf, stdin=None if pdf else subprocess.DEVNULL, capture_output=True, timeout=limit)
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
        differences.append(f"pages: {'more' if len(pages) > len(theirs) else 'fewer'} than Poppler's")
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
    if re.search(MORE_THAN_PAGES, plain):
        failures.append("range: it has more than pages")

    again_status, again = ours.pages(made)
    if again_status != 0 or again is None or len(again) != last - first + 1:
        failures.append(f"range: we read it as {again_status}")
        return
    before, after = words(" ".join(pages[first - 1 : last])), words(" ".join(again))
    if len(before) >= 10 and in_common(after, before)[0] < 0.98:
        differences.append("range: we read less of it than of the whole")
    in_theirs = poppler_pages(mine)
    if isinstance(in_theirs, str) or len(in_theirs) != last - first + 1:
        differences.append("range: Poppler doesn't read ours")
    if they_made:
        if len(made) > 1.5 * theirs.stat().st_size + 10_000:
            differences.append("range: much bigger than qpdf's")
        of_theirs = poppler_pages(theirs)
        if not isinstance(in_theirs, str) and not isinstance(of_theirs, str):
            a, b = words(" ".join(in_theirs)), words(" ".join(of_theirs))
            if len(b) >= 10 and in_common(a, b)[0] < 0.98:
                differences.append("range: Poppler reads less of ours than of qpdf's")


# All of it


def one(seed, index, given, ours):
    """What's found with the file number `index`."""
    chance = random.Random(f"{seed} {index}")
    with tempfile.TemporaryDirectory() as folder:
        folder = pathlib.Path(folder)
        known = None
        if index < len(given):
            pdf, kind = given[index].read_bytes(), "given"
        else:
            if given and chance.random() < 0.6:
                pdf, protected = chance.choice(given).read_bytes(), None
            else:
                pdf, known = made_up(chance)
                protected = False
                if chance.random() < 0.5:
                    pdf, protected = rewritten(chance, pdf, folder)
            kind = "made up"
            if known is None or chance.random() < 0.8:
                other = chance.choice(given).read_bytes() if given else made_up(chance)[0]
                pdf, kind = damaged(chance, pdf, other)
                known = None
        differences, failures, pages = compare(ours, pdf, folder, chance)
        if known is not None:
            expected = None if protected else [words(" ".join(page)) for page in known]
            if (pages and [words(page) for page in pages]) != expected:
                failures.append("pages: a made up PDF is misread")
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
