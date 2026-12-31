"""Tests for testdata/dblp_coauthors.py. Run with: python3 -m pytest tests"""

import gzip
import subprocess
import sys
from pathlib import Path

SCRIPT = Path(__file__).parent.parent / "testdata" / "dblp_coauthors.py"

SNAPSHOT = """<?xml version="1.0" encoding="ISO-8859-1"?>
<dblp>
<article mdate="2020-01-01" key="journals/tods/One">
<author>Ann</author>
<author orcid="0000">Bob</author>
<author>J&ouml;rg</author>
<year>2001</year>
</article><inproceedings mdate="2020-01-01" key="conf/sosp/Two">
<author>Ann</author>
<author>Bob</author>
<author>Dee</author>
<year>2002</year>
</inproceedings>
<inproceedings mdate="2020-01-01" key="conf/sosp/TooLate">
<author>Ann</author>
<author>Eve</author>
<year>2010</year>
</inproceedings>
<inproceedings mdate="2020-01-01" key="conf/sosp2/OtherVenue">
<author>Ann</author>
<author>Fay</author>
<year>2002</year>
</inproceedings>
<www mdate="2020-01-01" key="homepages/1">
<author>Ann</author>
<author>Ann Other</author>
</www>
</dblp>
"""


def convert(tmp_path: Path, *arguments: str) -> list[str]:
    path = tmp_path / "snapshot.xml.gz"
    path.write_bytes(gzip.compress(SNAPSHOT.encode("latin-1")))
    result = subprocess.run(
        [sys.executable, str(SCRIPT), str(path), *arguments],
        capture_output=True,
        text=True,
        check=True,
    )
    return result.stdout.split()


def test_links_each_pair_once_across_papers(tmp_path: Path) -> None:
    lines = convert(tmp_path, "2001", "2005", "journals/tods", "conf/sosp")
    # Ann 1, Bob 2, Jörg 3, Dee 4; Ann and Bob wrote both papers.
    assert lines == ["1,2", "1,3", "2,3", "1,4", "2,4"]


def test_only_the_chosen_years_and_venues_are_used(tmp_path: Path) -> None:
    assert convert(tmp_path, "2010", "2010", "conf/sosp") == ["1,2"]
    assert convert(tmp_path, "2002", "2002", "conf") == []
