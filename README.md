# About Cliquetool

Multi-purpose tool written in Rust for finding cliques within a graph,
building dense groups from the cliques, and generating reports on the results.
It is a rewrite of the [Go version](https://github.com/craigk5n/cliquetool);
see [what changed](#differences-from-the-go-version).

This project does a number of things with an undirected graph loaded
from a CSV file:
- Find most of the cliques, usually including the maximum clique, or all of
  them
- Build dense groups by adding highly connected nodes to the cliques, and
  merging groups that overlap
- Report on the results, including the best candidates for enlarging each
  group into a slightly less connected one

## Usage

```
cargo build --release
target/release/cliquetool -help
```

Options are carried out **in the order given**, so a setting such as `-minsize`
affects only what comes after it. For example, this finds all cliques of 5 or
more football teams, builds them into dense groups, and saves the groups of 8 or
more:

```
target/release/cliquetool -i testdata/2002_NCAAF.csv -minsize 5 -find -sort -rename \
  -writecsv 2002_NCAAF-cliques.csv -param testdata/2002_NCAAF-params.txt \
  -build -mergeparams 0.7 -merge -prune -prefix NCAAF_Conf_ \
  -sort -rename \
  -minsize 8 -writecsv 2002_NCAAF-build-groups.csv
```

And this creates a report from them:

```
target/release/cliquetool -i testdata/2002_NCAAF.csv \
  -loadgroupcsv 2002_NCAAF-build-groups.csv -verify doc/2002_NCAAF_report.md
```

`make` builds the program and does this for both sports data sets. The results
are in [doc](doc/). `make test` runs the tests and lints.

### Finding every clique

By default, `-find` can miss cliques whose members all belong to other cliques.
Use `-passes 0` before it to repeat the search until nothing new turns up, or
`-exact` to find every clique. Cliques that are part of a larger one are not
listed separately. The number found in the sample data:

| Data (minimum size) | 1 pass | `-passes 0` | `-exact` |
| --- | ---: | ---: | ---: |
| Basketball 2017-18 (8) | 40 | 41 | 41 |
| Basketball 2018-19 (8) | 33 | 33 | 33 |
| Soccer (8) | 28 | 28 | 28 |
| World Cup qualifiers (4) | 30 | 30 | 30 |
| Subcommittees (5) | 300 | 1,059 | 5,724 |
| Football (5) | 249 | 379 | 381 |
| Co-authors (5) | 5,215 | 5,953 | 6,460 |

`-exact` takes about as long as one pass for sparse graphs like these, and a
fraction of a second for any of them. However, a dense graph can
have so many cliques that finding them all takes too long or runs out of memory.
A random graph of 800 nodes with 30% of the possible links has 5.4 million of 5
or more nodes.

`-find` uses all processors, with or without `-exact`. To leave some free for
other work, use `-t` before it to set the number of threads. The output is the
same however many there are.

`-exact` finds only cliques of at least `-minsize`. The default search also
keeps smaller ones it comes across, which `-build` then uses, so the two can
lead to different groups.

### Finding the largest clique

`-maxclique` finds just one of the largest cliques and prints its members, which
is far faster than finding them all with `-find`:

```
target/release/cliquetool -dimacsinfile C1000.9.clq -timelimit 60 -maxclique
```

The search first looks for a large clique by changing one over and over (a
[tabu search](https://en.wikipedia.org/wiki/Tabu_search)). It then goes through
everything that could be larger, skipping whatever coloring shows cannot be. This
second step is what proves the result, and it can take longer than anyone could
wait. With `-timelimit`, you get the largest found by then, and a message that
there may be a larger one. Without it, the result is the same for any number of
threads. Loading the data does not count towards the limit.

To save the clique, use `-writecsv` after it. That leaves out groups smaller than
`-minsize`, which is 3 by default.

Results for some of the [DIMACS graphs](#dimacs-benchmark-set), using 4 threads:

| Graph | Largest found | Best known | |
| --- | ---: | ---: | --- |
| brock400_4 | 33 | 33 | proven within 1 minute |
| DSJC1000.5 | 15 | 15 | proven within 1 minute |
| gen400_p0.9_55 | 55 | 55 | proven within 1 minute |
| p_hat700-3 | 62 | 62 | proven within 4 minutes |
| brock800_4 | 26 | 26 | not proven in 5 minutes |
| keller5 | 27 | 27 | not proven in 5 minutes |
| C250.9 | 44 | 44 | not proven in 5 minutes |
| hamming10-4 | 40 | 40 | found within 15 seconds |
| C1000.9 | 68 | 68 | found within 15 seconds |
| C2000.9 | 78 | 80 | after about 15 seconds |
| C4000.5 | 17 | 18 | after about 30 seconds |

The best known sizes are from
[NPBench](https://dynaroars.github.io/npbench/clique.html) and the
[DIMACS benchmark set](https://iridia.ulb.ac.be/~fmascia/maximum_clique/).

### Hunting for a larger clique

When a graph is too hard to search in full, `-huntclique` spends all the time you
give it looking for as large a clique as possible, without trying to prove
anything:

```
target/release/cliquetool -v -dimacsinfile C2000.9.clq -huntclique 3600
```

It uses only the first step of `-maxclique`, from different starting points on
each thread, until time is up. Each run is different, so it can be worth running
it again. It shows the size of each larger clique as it finds it. With `-v` first, it
shows the members too, so you can stop it at any point. It suits large, dense graphs
without much structure. For some others, such as MANN_a45, `-maxclique` finds more.

### Performance

Time to find the cliques of 5 or more in the co-author data, which has 25,228
nodes and 139,818 links:

| Version | 1 thread | 2 threads | 4 threads | Cliques found |
| --- | ---: | ---: | ---: | ---: |
| Go | 0.58 s | 0.57 s | 0.58 s | 5,150 |
| Rust | 0.24 s | 0.22 s | 0.24 s | 5,215 |
| Rust with `-exact` | 0.22 s | | 0.13 s | 6,460 |

These are medians of seven runs, or five with `-exact`, including loading the data
and writing the results, on a laptop processor with 2 cores and 4 hardware threads
(Intel i5-7260U) that was also doing other work. Treat small differences as noise.
More threads make little difference because so little of the time is spent
searching.

Before the following changes, one thread took 14 seconds in Rust and 30 in Go.
They do not affect which cliques the Rust version finds. The Go version used to
find slightly different ones, depending on the number of threads.

- An index of the groups that each node is in makes it quick to check if a clique
  is part of one already found. Before, that meant looking at every group.
- The links between the neighbors of a node are stored as bits. Adding a node to a
  clique then only narrows down the candidates for the next one, rather than
  counting all their links again.

### Group parameters

`-build` and `-prune` need a file giving how connected each member of a group
must be. Each line has a group size, and either the fraction of the group (up
to 1.0) or the number of members (above 1.0) that a node must link to. Groups
larger than any listed use the fraction for the largest. See
[2002_NCAAF-params.txt](testdata/2002_NCAAF-params.txt).

## Terminology

In the source code, "node" and "link" are used rather than the more common
(at least in CS graph theory) vertex and edge.  The terms "group" is
used the code to refer to a graph.
A "group of nodes conected by links" is the same
as a "graph of vertices connected by edges"

## What is the maximum clique
A clique in a graph is a set of nodes, where every node
in this set is adjacent (connected) to every other in the set.
In other words, each node in this max clique set is connected to every other
node.
Finding the size of a maximum
clique in a given graph is one of the fundamental
[NP-hard](https://en.wikipedia.org/wiki/NP-hardness) problems.

## The Algorithm

This describes the default search. `-exact` uses the
[Bron-Kerbosch algorithm](https://en.wikipedia.org/wiki/Bron%E2%80%93Kerbosch_algorithm).

I actually developed the algorithm for finding cliques on my own many
years ago before realing this was a long-studied area of Computer Science.
A coworker pointed out some of the research around graph theory and
I realized I reinvented something very similar to what others had
already done.

This is a
["branch and bound"](https://www.geeksforgeeks.org/branch-and-bound-algorithm/)
solution to the Maximum Clique.  It works well for sparsely connected data.
It runs pretty fast on some of the included test data, but it will slow to
a crawl on some of the highly-connected DIMACS data below (like many similar
algorithms).

## Data

Included in this repo are a few sample data sets.
The DIMACS data is what is traditionally used to evaluate
graph analysis tools.  However, as a college sports fan,
the basketball and football schedules are a more fun
challenge.

### NCAA Basketball Schedule for 2017-2018

This data set is the complete schedule of NCAA basketball
games for the 2017-18 season.  From this data set you should be able to
determine the conference membership since each team plays
every other team in the same conference at least once (typically twice).
And no team that is not a member of a conference plays all teams in
that conference.  This is a simple example where finding all the cliques
within the data will find all the conferences.
The data file is in the
[testdata](testdata/) subdirectory
as [2018_NCAAB.csv](testdata/2018_NCAAB.csv).
The original source of this schedule was not recorded. Three schools are listed
under two names: Mississippi State (also "Miss State"), SIU Edwardsville ("SIUE")
and South Carolina Upstate ("USC Upstate").

### NCAA Basketball Schedule for 2018-2019

This is the next season, from a source that uses one name for each school. Every
conference is a clique, and all 32 are found. The data file is
[2019_NCAAB.csv](testdata/2019_NCAAB.csv), with 651 teams and 4,433 links.

It was made from the 2019 schedule in
[hoopR-mbb-data](https://github.com/sportsdataverse/hoopR-mbb-data) by
SportsDataverse, which collects it from ESPN and releases it under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Only the names of the
teams that played each other were kept, with repeat games removed.

### Soccer Leagues for 2018-2019

This has 28 soccer leagues, mostly European, with 565 teams and 4,659 links. As
in college basketball, every team plays all the others in its league, so each
league is a clique. The Champions League and the Austrian and German cups link
teams from different leagues. The data file is
[2019_soccer.csv](testdata/2019_soccer.csv).

It was made from the 2018-19 season in
[football.json](https://github.com/openfootball/football.json), which is released
under CC0 1.0.

### World Cup Qualifiers for 2018

This small data set links national teams that met in qualifiers for the 2018 World
Cup: 207 teams and 425 links. Most of the cliques are qualifying groups. The data
file is [2018_world_cup_qualifiers.csv](testdata/2018_world_cup_qualifiers.csv).

It was made from
[international_results](https://github.com/martj42/international_results), which
is released under CC0 1.0.

### US Congress Subcommittees

This links members of the US Congress who sat on the same subcommittee in
December 2026: 510 members and 12,872 links. Each subcommittee is a clique, but
members sit on several, so the cliques overlap heavily and one search pass misses
most of them. The data file is
[us_subcommittees.csv](testdata/us_subcommittees.csv).

It was made from
[congress-legislators](https://github.com/unitedstates/congress-legislators),
which is released under CC0 1.0.

[open_data.py](testdata/open_data.py) made these four files, and describes how to
make them again or use other seasons.

### NCAA Football Schedule for 2002

This data set came from
[Soren Sorensen's college football rankings](http://sorensen.info/rankings/Sorensen%20Rankings%20Home%20Page.html),
which credit [Peter Wolfe](https://wolferatings.com/) as the main source of
results for 2000 to 2024. The text file it was made from is no longer at its
original address. The site now has a
[CSV file of the 2002 games](http://sorensen.info/rankings/CF_Output/2002/CF_2002_List_Game.csv),
which is similar but not identical: some teams are named differently.
You can check the results against the
[actual conference membership](http://sorensen.info/rankings/CF_Output/2002/CF_2002_Conferences.html).
The data file is [2002_NCAAF.csv](testdata/2002_NCAAF.csv).

The full report is [here](doc/2002_NCAAF_report.md).

### Computer Systems Co-authors

This larger data set links people who wrote a paper together at one of eight
computer systems conferences (SOSP, OSDI, NSDI, SIGCOMM, ASPLOS, ISCA, MICRO
and HPCA) up to 2024. It has 25,228 people and 139,818 links. All the authors
of a paper form a clique, so there are many to find. People are numbered
rather than named. The data file is
[dblp_systems.csv](testdata/dblp_systems.csv).

It was made from the
[November 2026 snapshot](https://doi.org/10.4230/dblp.xml.2026-11-01) of the
[dblp computer science bibliography](https://dblp.org), which is released under
[CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/). To make it again,
or to choose other conferences and years, download the snapshot and run:

```
python3 testdata/dblp_coauthors.py dblp-2026-11-01.xml.gz 1967 2024 \
  conf/sosp conf/osdi conf/nsdi conf/sigcomm conf/asplos conf/isca \
  conf/micro conf/hpca > testdata/dblp_systems.csv
```

### DIMACS Benchmark Set

There is some useful data for finding the max clique in the following data sets:
- [DIMACS benchmark set](https://iridia.ulb.ac.be/~fmascia/maximum_clique/DIMACS-benchmark)

## License

The code is released under the [Apache License 2.0](LICENSE). That license does
not cover the sample data:

- The co-author, soccer, World Cup and Congress data come from sources released
  under CC0 1.0.
- The 2018-19 basketball schedule comes from a source released under CC BY 4.0.
- No license was found for the football schedule, and the source of the 2017-18
  basketball schedule is unknown. Both list only which teams played each other.

## Background Reading
- [Graph_theory](https://en.wikipedia.org/wiki/Graph_theory)
- [Graph Theory - Fundamentals](https://www.tutorialspoint.com/graph_theory/graph_theory_fundamentals.htm)
- [Dense Graph](https://en.wikipedia.org/wiki/Dense_graph)

## Differences from the Go version

The options are the same, apart from those below, and so are the 39 football
groups found by the example above. These problems in the Go version are fixed:

- **`-merge` had no effect.** It now merges groups.
- **`-passes` crashed** with any value but 1 if used before `-find`. It also
  rechecked the wrong groups.
- `-find` missed cliques of exactly `-minsize` nodes that had no outside links.
- `-loadgroupcsv` gave each group the name of the next one.
- `-prune` skipped some groups, and dropped all copies of a group if pruning
  made several identical.
- Group parameters: `10 0.8` required 9 links rather than 8 because of rounding.
  Sizes above the largest listed used its number of links, not its density.
- Reports never listed related groups, left out nodes in the highest number of
  groups, and put the groups of least concern first with `-reportbyconcern`.
  Their HTML was malformed and names were not escaped.
- `-build` could give several groups the same name.
- Empty names in input files, and options such as `-sort` used before there were
  any groups, caused a crash.

Other changes:

- `-exact` is new.
- `-maxclique` and `-huntclique` print only the names to stdout, and their messages to
  stderr.
- `-t` uses all processors by default rather than one, and the output does not
  depend on it.
- There is no `-removesubsets`, as `-build`, `-merge` and `-prune` always do it.
- Messages go to stderr, so `-verify -` writes only the report to stdout.
- All options are checked before any are carried out.
- Failing to write a file is an error, with a non-zero exit status.
- Input that is not UTF-8 is read as Latin-1. Output is always UTF-8.
- Names containing commas are supported if quoted. Spaces around names, and
  links from a node to itself, are ignored.
- Groups of the same size may be in a different order, and so have different
  numbers after `-rename`.
