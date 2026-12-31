#!/usr/bin/env python3
"""Convert openly licensed data into CSV files of linked pairs for cliquetool.

Usage:
  open_data.py soccer DIRECTORY > links.csv
      DIRECTORY holds one season of https://github.com/openfootball/football.json
      Teams that played each other are linked.
  open_data.py basketball SCHEDULE.parquet > links.csv
      SCHEDULE is from mbb/schedules/parquet in
      https://github.com/sportsdataverse/hoopR-mbb-data (needs pyarrow)
      Teams that played each other are linked.
  open_data.py qualifiers RESULTS.csv FIRST_DATE LAST_DATE > links.csv
      RESULTS is from https://github.com/martj42/international_results
      Teams that met in a World Cup qualifier are linked.
      Dates are YYYY-MM-DD.
  open_data.py congress COMMITTEE_MEMBERSHIP.json > links.csv
      From https://github.com/unitedstates/congress-legislators
      Members of the same subcommittee are linked.
"""

import csv
import datetime
import itertools
import json
import re
import sys
from collections.abc import Callable, Iterable, Iterator
from pathlib import Path

Link = tuple[str, str]

# Teams in European competitions are followed by a country, as in "Ajax (NED)".
COUNTRY = re.compile(r" \([A-Z]{3}\)$")
# Committees have codes such as SSAF, and their subcommittees SSAF13.
COMMITTEE_CODE_LENGTH = 4


def soccer(directory: str) -> Iterator[Link]:
    paths = sorted(Path(directory).glob("*.json"))
    if not paths:
        sys.exit(f"No JSON files in {directory}")
    for path in paths:
        for match in json.loads(path.read_text(encoding="utf-8"))["matches"]:
            yield COUNTRY.sub("", match["team1"]), COUNTRY.sub("", match["team2"])


def basketball(path: str) -> Iterator[Link]:
    import pyarrow.parquet

    columns = ["home_location", "away_location"]
    for game in pyarrow.parquet.read_table(path, columns=columns).to_pylist():
        yield game["home_location"], game["away_location"]


def qualifiers(path: str, first: str, last: str) -> Iterator[Link]:
    try:
        start, end = map(datetime.date.fromisoformat, (first, last))
    except ValueError as error:
        sys.exit(f"Dates must be YYYY-MM-DD: {error}")
    with open(path, encoding="utf-8", newline="") as results:
        for match in csv.DictReader(results):
            if (
                match["tournament"] == "FIFA World Cup qualification"
                and start <= datetime.date.fromisoformat(match["date"]) <= end
            ):
                yield match["home_team"], match["away_team"]


def congress(path: str) -> Iterator[Link]:
    committees = json.loads(Path(path).read_text(encoding="utf-8"))
    for code, members in committees.items():
        if len(code) > COMMITTEE_CODE_LENGTH:
            yield from itertools.combinations((m["name"] for m in members), 2)


def distinct(links: Iterable[Link]) -> list[Link]:
    """Return each linked pair once, in order, whichever way round it was."""
    return sorted({(min(a, b), max(a, b)) for a, b in links if a != b})


SOURCES: dict[str, tuple[Callable[..., Iterator[Link]], int]] = {
    "soccer": (soccer, 1),
    "basketball": (basketball, 1),
    "qualifiers": (qualifiers, 3),
    "congress": (congress, 1),
}


def main() -> None:
    source, arguments = sys.argv[1:2], sys.argv[2:]
    if not source or source[0] not in SOURCES:
        sys.exit(__doc__)
    read, count = SOURCES[source[0]]
    if len(arguments) != count:
        sys.exit(__doc__)
    sys.stdout.reconfigure(encoding="utf-8")
    csv.writer(sys.stdout, lineterminator="\n").writerows(distinct(read(*arguments)))


if __name__ == "__main__":
    main()
