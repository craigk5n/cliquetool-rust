#!/usr/bin/env python3
"""Convert a dblp XML snapshot into a CSV of co-author links for cliquetool.

Each author is a node, numbered in order of first appearance, and each pair of
authors who wrote a paper together is one link. Names are not written.

Snapshots are at https://drops.dagstuhl.de/entities/collection/10.4230/dblp.xml
and are released under CC0 1.0.

Usage:
  dblp_coauthors.py SNAPSHOT.xml.gz FIRST_YEAR LAST_YEAR VENUE... > links.csv

VENUE is the start of a dblp key, such as conf/sosp or journals/tods.
"""

import gzip
import itertools
import re
import sys
from collections.abc import Iterable, Iterator

RECORD_START = re.compile(r'<(article|inproceedings) [^>]*?key="([^"]+)"')
RECORD_END = re.compile(r"</(article|inproceedings)>")
AUTHOR = re.compile(r"<author[^>]*>([^<]+)</author>")
YEAR = re.compile(r"<year>(\d+)</year>")


def papers(lines: Iterable[str]) -> Iterator[tuple[str, int, list[str]]]:
    """Yield (venue, year, authors) for each article and conference paper."""
    venue, year, authors = None, None, []
    for line in lines:
        # One line can end a record and start the next.
        if venue and RECORD_END.search(line):
            if year:
                yield venue, year, authors
            venue = None
        if start := RECORD_START.search(line):
            venue, year, authors = start[2].rpartition("/")[0], None, []
        if venue:
            authors += AUTHOR.findall(line)
            if found := YEAR.search(line):
                year = int(found[1])


def links(selected: Iterable[list[str]]) -> Iterator[tuple[int, int]]:
    """Yield each distinct pair of co-authors once, as numbers."""
    ids: dict[str, int] = {}
    seen: set[tuple[int, int]] = set()
    for authors in selected:
        numbers = [ids.setdefault(name, len(ids) + 1) for name in authors]
        for a, b in itertools.combinations(numbers, 2):
            pair = (min(a, b), max(a, b))
            if a != b and pair not in seen:
                seen.add(pair)
                yield pair


def main() -> None:
    if len(sys.argv) < 5:
        sys.exit(__doc__)
    path, first, last, *venues = sys.argv[1:]
    years = range(int(first), int(last) + 1)
    wanted = set(venues)
    # Names are only compared, so character entities can be left as they are.
    with gzip.open(path, "rt", encoding="latin-1") as snapshot:
        selected = (
            authors
            for venue, year, authors in papers(snapshot)
            if venue in wanted and year in years
        )
        for a, b in links(selected):
            print(f"{a},{b}")


if __name__ == "__main__":
    main()
