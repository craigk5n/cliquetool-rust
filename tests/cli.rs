//! Runs the program on small graphs and on the sample data.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BASKETBALL: &str = "testdata/2018_NCAAB.csv";
const BASKETBALL_2019: &str = "testdata/2019_NCAAB.csv";
const SOCCER: &str = "testdata/2019_soccer.csv";
const QUALIFIERS: &str = "testdata/2018_world_cup_qualifiers.csv";
const SUBCOMMITTEES: &str = "testdata/us_subcommittees.csv";
const FOOTBALL: &str = "testdata/2002_NCAAF.csv";
const COAUTHORS: &str = "testdata/dblp_systems.csv";
const FOOTBALL_PARAMS: &str = "testdata/2002_NCAAF-params.txt";

/// A directory for one test's files.
struct Workspace(PathBuf);

impl Workspace {
    fn new(test: &str) -> Self {
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_owned()
    }

    fn write(&self, name: &str, text: &str) -> String {
        let path = self.path(name);
        std::fs::write(&path, text).unwrap();
        path
    }
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cliquetool"))
        .args(args)
        .output()
        .unwrap()
}

fn run_ok(args: &[&str]) -> Output {
    let output = run(args);
    assert!(output.status.success(), "{}", stderr(&output));
    output
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn graph(path: &str) -> cliquetool::Graph {
    cliquetool::read_csv_graph(Path::new(path)).unwrap()
}

#[test]
fn basketball_cliques_are_complete_and_cannot_be_extended() {
    let work = Workspace::new("basketball");
    let csv = work.path("cliques.csv");
    run_ok(&[
        "-infile",
        BASKETBALL,
        "-minsize",
        "8",
        "-find",
        "-sort",
        "-rename",
        "-writecsv",
        &csv,
    ]);
    let graph = graph(BASKETBALL);
    let groups = cliquetool::read_groups(Path::new(&csv), &graph).unwrap();
    assert_eq!(groups.len(), 40);
    assert_eq!(groups[0].len(), 15);
    for group in &groups {
        assert_eq!(
            group.internal_links(&graph),
            group.len() * (group.len() - 1)
        );
        assert!(graph.node_ids().all(|id| {
            group.members.contains(&id) || graph.links_into(id, &group.members) < group.len()
        }));
    }
}

#[test]
fn football_pipeline_output_meets_the_parameters() {
    let work = Workspace::new("football");
    let csv = work.path("groups.csv");
    let pipeline = [
        "-i",
        FOOTBALL,
        "-minsize",
        "5",
        "-find",
        "-param",
        FOOTBALL_PARAMS,
        "-build",
        "-mergeparams",
        "0.7",
        "-merge",
        "-prune",
        "-prefix",
        "NCAAF_Conf_",
        "-sort",
        "-rename",
        "-minsize",
        "8",
        "-writecsv",
        &csv,
    ];
    run_ok(&pipeline);
    let first = read(&csv);
    run_ok(&pipeline);
    assert_eq!(first, read(&csv), "output should not vary between runs");

    let graph = graph(FOOTBALL);
    let params = cliquetool::GroupParams::read(Path::new(FOOTBALL_PARAMS)).unwrap();
    let groups = cliquetool::read_groups(Path::new(&csv), &graph).unwrap();
    assert!(!groups.is_empty());
    let mut names = BTreeSet::new();
    for group in &groups {
        assert!(group.len() >= 8);
        assert!(names.insert(&group.name));
        for &id in &group.members {
            assert!(graph.links_into(id, &group.members) >= params.min_links(group.len()));
        }
        assert!(!groups
            .iter()
            .any(|g| g.name != group.name && g.shared_with(group) == group.len()));
    }
}

#[test]
fn groups_survive_being_written_and_loaded() {
    let work = Workspace::new("round_trip");
    let links = work.write("links.csv", "a,\"b, c\"\n\"b, c\",d\na,d\ne,f\nf,g\ne,g\n");
    let groups = "group,member\n\nG1,a\nG1,\"b, c\"\nG1,d\nG2,e\nG2,f\nG2,g\n";
    let input = work.write("in.csv", groups);
    let output = work.path("out.csv");
    let result = run_ok(&["-i", &links, "-loadgroupcsv", &input, "-writecsv", &output]);
    assert_eq!(read(&output), groups);
    assert!(stderr(&result).contains("Wrote 2 groups (largest is 3)"));
}

#[test]
fn bad_lines_and_unknown_members_are_skipped_with_a_warning() {
    let work = Workspace::new("bad_input");
    let links = work.write("links.csv", "a,b\n\na,\nx,y,z\nb,c\na,c\n");
    let groups = work.write("groups.csv", "group,member\nG,a\nG,b\nG,c\nG,nobody\nG,a\n");
    let output = work.path("out.csv");
    let result = run_ok(&["-i", &links, "-loadgroupcsv", &groups, "-writecsv", &output]);
    assert!(stderr(&result).contains("skipped 2 invalid lines"));
    assert!(stderr(&result).contains("'nobody' is not in the graph"));
    assert_eq!(read(&output), "group,member\n\nG,a\nG,b\nG,c\n");
}

#[test]
fn dimacs_files_are_read() {
    let work = Workspace::new("dimacs");
    let input = work.write(
        "g.clq",
        "c comment\np edge 4 4\ne 1 2\ne 2 3\ne 1 3\ne 3 4\n",
    );
    let output = work.path("out.csv");
    run_ok(&[
        "-dimacsinfile",
        &input,
        "-find",
        "-rename",
        "-writecsv",
        &output,
    ]);
    assert_eq!(read(&output).lines().count(), 2 + 3);
}

#[test]
fn a_report_on_stdout_contains_nothing_else() {
    let markdown = run_ok(&["-i", FOOTBALL, "-minsize", "8", "-find", "-verify", "-"]);
    let markdown = String::from_utf8(markdown.stdout).unwrap();
    assert!(markdown.starts_with("# Cliquetool Group Verification Results\n"));

    let html = run_ok(&[
        "-i",
        FOOTBALL,
        "-find",
        "-html",
        "-reportbyconcern",
        "-report",
        "-",
    ]);
    let html = String::from_utf8(html.stdout).unwrap();
    assert!(html.starts_with("<!DOCTYPE html>") && html.ends_with("</html>\n"));
}

#[test]
fn problems_are_reported_without_a_crash() {
    let missing_dir = "/nonexistent/out.csv";
    for (args, message) in [
        (&[][..], "no options given"),
        (&["-find"], "before using -find"),
        (&["-sort"], "no groups for -sort"),
        (&["-rename"], "no groups for -rename"),
        (&["-merge"], "no groups for -merge"),
        (&["-i", FOOTBALL, "-loadgroupcsv"], "requires a filename"),
        (
            &["-i", FOOTBALL, "-find", "-build"],
            "-param before using -build",
        ),
        (&["-i", "/nonexistent.csv"], "/nonexistent.csv: "),
        (
            &["-i", FOOTBALL, "-find", "-writecsv", missing_dir],
            missing_dir,
        ),
        (
            &["-i", FOOTBALL, "-find", "-verify", missing_dir],
            missing_dir,
        ),
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(
            stderr(&output).contains(message),
            "{args:?}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn unsaved_groups_cause_a_warning() {
    let output = run_ok(&["-i", FOOTBALL, "-minsize", "8", "-find"]);
    assert!(stderr(&output).contains("final data was not saved"));
}

#[test]
fn version_and_help_are_shown() {
    for (option, text) in [("-version", "cliquetool version"), ("-help", "Usage:")] {
        let output = run_ok(&[option]);
        assert!(String::from_utf8(output.stdout).unwrap().contains(text));
    }
}

#[test]
fn repeating_verbose_shows_more() {
    let lines = |args: &[&str]| stderr(&run_ok(args)).lines().count();
    let quiet = lines(&["-i", FOOTBALL, "-find"]);
    let verbose = lines(&["-v", "-i", FOOTBALL, "-find"]);
    let very_verbose = lines(&["-v", "-v", "-i", FOOTBALL, "-find"]);
    assert!(quiet < verbose && verbose < very_verbose);
}

#[test]
fn a_stray_quote_affects_only_its_own_line() {
    let work = Workspace::new("stray_quote");
    let links = work.write("q.csv", "a,b\nb,c\nc,a\n\"x,y\nd,e\ne,f\nd,f\n");
    let result = run_ok(&["-i", &links, "-find"]);
    assert!(stderr(&result).contains("Loaded 8 nodes"));
}

#[test]
fn latin_1_files_are_read() {
    let work = Workspace::new("latin_1");
    let input = work.path("in.csv");
    std::fs::write(&input, b"Jos\xe9,b\nb,c\nc,Jos\xe9\n").unwrap();
    let output = work.path("out.csv");
    run_ok(&["-i", &input, "-find", "-rename", "-writecsv", &output]);
    assert!(read(&output).contains("cliquetool00000,José\n"));

    std::fs::write(&input, b"c Jos\xe9\ne 1 2\n").unwrap();
    assert!(stderr(&run_ok(&["-dimacs", &input])).contains("Loaded 2 nodes"));
}

#[test]
fn exact_finds_every_clique_in_the_sample_data() {
    let work = Workspace::new("exact");
    let csv = work.path("cliques.csv");
    // The counts were confirmed with a separate implementation.
    for (data, min_size, count, largest) in [
        (BASKETBALL, "8", 41, 15),
        (BASKETBALL_2019, "8", 33, 15),
        (SOCCER, "8", 28, 26),
        (QUALIFIERS, "4", 30, 10),
        (SUBCOMMITTEES, "5", 5724, 50),
        (FOOTBALL, "5", 381, 11),
        (COAUTHORS, "5", 6460, 76),
    ] {
        run_ok(&[
            "-i",
            data,
            "-minsize",
            min_size,
            "-exact",
            // Has no effect with -exact.
            "-passes",
            "2",
            "-find",
            "-writecsv",
            &csv,
        ]);
        let groups = cliquetool::read_groups(Path::new(&csv), &graph(data)).unwrap();
        assert_eq!((groups.len(), groups[0].len()), (count, largest), "{data}");
    }
}

#[test]
fn exact_affects_only_a_later_find() {
    let work = Workspace::new("exact-order");
    let csv = work.path("cliques.csv");
    run_ok(&[
        "-i",
        FOOTBALL,
        "-minsize",
        "5",
        "-find",
        "-exact",
        "-writecsv",
        &csv,
    ]);
    let groups = cliquetool::read_groups(Path::new(&csv), &graph(FOOTBALL)).unwrap();
    assert_eq!(groups.len(), 249);
}

#[test]
fn the_number_of_threads_does_not_affect_the_output() {
    let work = Workspace::new("threads");
    for exact in [&[][..], &["-exact"]] {
        let outputs = ["1", "2", "7"].map(|threads| {
            let csv = work.path("cliques.csv");
            let find = ["-t", threads, "-passes", "0", "-find", "-writecsv", &csv];
            run_ok(&[&["-i", FOOTBALL, "-minsize", "5"], exact, &find].concat());
            read(&csv)
        });
        assert!(!outputs[0].is_empty());
        assert!(outputs.iter().all(|output| *output == outputs[0]));
    }
}

#[test]
fn the_largest_clique_is_printed_and_can_be_written() {
    let work = Workspace::new("largest");
    let csv = work.path("largest.csv");
    let output = run_ok(&["-i", SUBCOMMITTEES, "-maxclique", "-writecsv", &csv]);
    let text = stderr(&output);
    assert!(text.contains("The largest clique has 50 nodes."), "{text}");
    assert!(!text.contains("Warning"), "{text}");
    let graph = graph(SUBCOMMITTEES);
    let groups = cliquetool::read_groups(Path::new(&csv), &graph).unwrap();
    assert_eq!(groups.len(), 1);
    let names: Vec<&str> = groups[0].members.iter().map(|&id| graph.name(id)).collect();
    let printed = String::from_utf8(output.stdout).unwrap();
    assert_eq!(printed.lines().collect::<Vec<_>>(), names);
    assert_eq!(names.len(), 50);
}

#[test]
fn a_time_limit_stops_looking_for_the_largest_clique() {
    let work = Workspace::new("timelimit");
    // Most pairs are linked, which makes this slow to search in full.
    let links: String = (0..400)
        .flat_map(|a| (0..a).map(move |b| (a, b)))
        .filter(|(a, b)| (a * a + b * 7 + a * b) % 11 != 0)
        .map(|(a, b)| format!("e {a} {b}\n"))
        .collect();
    let file = work.write("dense.clq", &links);
    let output = run_ok(&["-dimacs", &file, "-timelimit", "0.01", "-maxclique"]);
    assert!(stderr(&output).contains("there may be a larger one"));
    assert!(!output.stdout.is_empty());
}

#[test]
fn hunting_for_a_clique_prints_it_and_can_write_it() {
    let work = Workspace::new("hunt");
    let csv = work.path("hunted.csv");
    let output = run_ok(&[
        "-v",
        "-i",
        SUBCOMMITTEES,
        "-huntclique",
        "0.2",
        "-writecsv",
        &csv,
    ]);
    let text = stderr(&output);
    assert!(text.contains("there may be a larger one"), "{text}");
    assert!(!text.contains("Warning"), "{text}");
    // These names have spaces and commas in them.
    let mut logged = text
        .lines()
        .filter_map(|line| line.strip_prefix("Its nodes are:\t"));
    assert_eq!(logged.next_back().unwrap().split('\t').count(), 50);
    let graph = graph(SUBCOMMITTEES);
    let groups = cliquetool::read_groups(Path::new(&csv), &graph).unwrap();
    let names: Vec<&str> = groups[0].members.iter().map(|&id| graph.name(id)).collect();
    let printed = String::from_utf8(output.stdout).unwrap();
    assert_eq!(printed.lines().collect::<Vec<_>>(), names);
    let largest = cliquetool::find_largest_clique(&graph, None).members;
    assert_eq!(names.len(), largest.len());
}
