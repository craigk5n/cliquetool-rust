# Builds cliquetool, then uses it on the sample data to create reports.

CLIQUETOOL = target/release/cliquetool

.PHONY: all build test reports clean

all: build reports

build:
	cargo build --release

test:
	cargo test
	cargo clippy --all-targets -- -D warnings

reports: doc/2018_NCAAB_report.md doc/2002_NCAAF_report.md

$(CLIQUETOOL): Cargo.toml $(wildcard src/*.rs src/report/*.rs)
	cargo build --release

# Find all cliques in the 2018 college basketball schedule data.
doc/2018_NCAAB_report.md: $(CLIQUETOOL) testdata/2018_NCAAB.csv
	$(CLIQUETOOL) -infile testdata/2018_NCAAB.csv \
		-passes 1 -minsize 8 -find -sort -rename \
		-writecsv 2018_NCAAB-cliques.csv
	$(CLIQUETOOL) -infile testdata/2018_NCAAB.csv \
		-loadgroupcsv 2018_NCAAB-cliques.csv -verify $@

# Find all cliques in the 2002 college football schedule data, use them to
# build dense groups, and report on those of size 8 or larger.
doc/2002_NCAAF_report.md: $(CLIQUETOOL) testdata/2002_NCAAF.csv testdata/2002_NCAAF-params.txt
	$(CLIQUETOOL) -i testdata/2002_NCAAF.csv -minsize 5 -find -sort -rename \
		-writecsv 2002_NCAAF-cliques.csv -param testdata/2002_NCAAF-params.txt \
		-build -mergeparams 0.7 -merge -prune -prefix NCAAF_Conf_ \
		-sort -rename \
		-minsize 8 -writecsv 2002_NCAAF-build-groups.csv
	$(CLIQUETOOL) -i testdata/2002_NCAAF.csv \
		-loadgroupcsv 2002_NCAAF-build-groups.csv -verify $@

clean:
	cargo clean
	rm -f 2018_NCAAB-cliques.csv 2002_NCAAF-cliques.csv 2002_NCAAF-build-groups.csv
