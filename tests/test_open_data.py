"""Tests for testdata/open_data.py. Run with: python3 -m pytest tests"""

import json
import subprocess
import sys
from pathlib import Path

import pytest

SCRIPT = Path(__file__).parent.parent / "testdata" / "open_data.py"


def run(*arguments: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(SCRIPT), *arguments],
        capture_output=True,
        encoding="utf-8",
    )


def convert(*arguments: str) -> list[str]:
    result = run(*arguments)
    assert result.returncode == 0, result.stderr
    return result.stdout.splitlines()


def test_soccer_links_each_pair_once_across_competitions(tmp_path: Path) -> None:
    def write(name: str, *matches: tuple[str, str]) -> None:
        games = [{"team1": a, "team2": b} for a, b in matches]
        text = json.dumps({"matches": games})
        (tmp_path / name).write_text(text, encoding="utf-8")

    write("nl.1.json", ("PSV", "Ajax"), ("Ajax", "PSV"), ("PSV", "PSV"))
    write("uefa.cl.json", ("Ajax (NED)", "Atlético (ESP)"))
    assert convert("soccer", str(tmp_path)) == ["Ajax,Atlético", "Ajax,PSV"]


def test_soccer_needs_some_files(tmp_path: Path) -> None:
    assert "No JSON files" in run("soccer", str(tmp_path)).stderr


def test_basketball_links_teams_by_school(tmp_path: Path) -> None:
    pyarrow = pytest.importorskip("pyarrow")
    parquet = pytest.importorskip("pyarrow.parquet")
    path = tmp_path / "schedule.parquet"
    games = {
        "home_location": ["Yale", "Brown", "Yale"],
        "away_location": ["Brown", "Yale", "Duke"],
        "home_score": [1, 2, 3],
    }
    parquet.write_table(pyarrow.table(games), path)
    assert convert("basketball", str(path)) == ["Brown,Yale", "Duke,Yale"]


def test_qualifiers_are_chosen_by_tournament_and_date(tmp_path: Path) -> None:
    path = tmp_path / "results.csv"
    qualifier = "FIFA World Cup qualification"
    path.write_text(
        "date,home_team,away_team,tournament\n"
        f"2015-01-01,Peru,Chile,{qualifier}\n"
        "2015-01-02,Peru,Spain,Friendly\n"
        f"2017-12-31,Chile,Brazil,{qualifier}\n"
        f"2018-01-01,Peru,Brazil,{qualifier}\n",
        encoding="utf-8",
    )
    lines = convert("qualifiers", str(path), "2015-01-01", "2017-12-31")
    assert lines == ["Brazil,Chile", "Chile,Peru"]


def test_qualifiers_reject_badly_written_dates(tmp_path: Path) -> None:
    result = run("qualifiers", str(tmp_path / "unread"), "2015-6-1", "2017-12-31")
    assert result.returncode == 1
    assert "YYYY-MM-DD" in result.stderr


def test_congress_links_members_of_subcommittees_only(tmp_path: Path) -> None:
    path = tmp_path / "members.json"
    committees = {"SSAF": ["Ann", "Bob", "Cy", "Dee, Jr."]}
    committees |= {"SSAF13": ["Bob", "Ann"], "SSAF14": ["Dee, Jr.", "Bob"]}
    text = {code: [{"name": n} for n in names] for code, names in committees.items()}
    path.write_text(json.dumps(text), encoding="utf-8")
    assert convert("congress", str(path)) == ["Ann,Bob", 'Bob,"Dee, Jr."']


@pytest.mark.parametrize("arguments", [[], ["tennis", "x"], ["soccer"]])
def test_wrong_arguments_show_the_usage(arguments: list[str]) -> None:
    result = run(*arguments)
    assert result.returncode == 1
    assert "Usage:" in result.stderr
