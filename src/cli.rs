//! The command line. Options are actions that run in the order given, so the
//! same option can be repeated and a setting affects only what comes after it.

use std::ffi::OsString;
use std::io::Write;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::report::{self, Format, Order};
use crate::{
    build_groups, find_all_cliques, find_cliques, find_largest_clique, hunt_for_clique,
    merge_groups, prune_groups, read_csv_graph, read_dimacs_graph, read_groups, rename_groups,
    sort_by_size, write_groups, Graph, Group, GroupParams, LargestClique, Passes,
    DEFAULT_MERGE_RATIO,
};

const USAGE: &str = "\
Find cliques in a graph, build dense groups from them, and report on the results.

Usage: cliquetool OPTIONS...

Options are carried out in the order given.

Input:
  -i, -infile FILE       Load a graph from a CSV file of linked node pairs
  -dimacsinfile FILE     Load a graph from a DIMACS ASCII file
  -loadgroupcsv FILE     Load groups written by -writecsv
  -p, -param FILE        Load group parameters, needed by -build and -prune

Settings:
  -minsize N             Smallest group to find, prune or write (default 3)
  -passes N              Search passes for -find; 0 repeats until done (default 1)
  -exact                 Make -find find every clique not inside a larger one,
                         ignoring -passes; fast for sparse graphs, but may
                         never finish for dense ones
  -t, -threads N         Threads for finding cliques (default is all processors);
                         does not affect what is found
  -timelimit SECONDS     Longest time for -maxclique to take; it then uses the
                         largest found so far (default is no limit)
  -mergeparam RATIO      Overlap needed by -merge, up to 1.0 (default 0.6)
  -prefix NAME           Group name prefix for -rename (default cliquetool)

Actions:
  -f, -find              Find cliques
  -maxclique             Find just one of the largest cliques, and print it
  -huntclique SECONDS    Keep looking for as large a clique as possible for this
                         long, and print the largest found; each run is different.
                         With -v first, this shows each one as it is found
  -b, -build             Expand groups with nodes that meet the parameters
  -merge                 Merge overlapping groups
  -prune                 Remove members that do not meet the parameters
  -sort                  Sort groups, largest first
  -rename                Rename groups by position

Output:
  -writecsv FILE         Write groups to a CSV file
  -markdown, -html       Set the report format (default markdown)
  -reportbysize          Report the largest groups first (default)
  -reportbyconcern       Report groups that may have the wrong members first
  -verify, -report FILE  Write a report; use - for stdout

Other:
  -v, -verbose           Show more detail; repeat for even more
  -version               Show the version
  -h, -help              Show this help
";

/// Far more than is useful. Starting too many can crash the program.
const MAX_THREADS: usize = 1024;

/// About 30 years.
const MAX_SECONDS: f64 = 1e9;

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error("{0}")]
    Usage(String),
    #[error(transparent)]
    Tool(#[from] crate::Error),
    #[error("starting {threads} threads: {source}")]
    Threads {
        threads: NonZeroUsize,
        source: rayon::ThreadPoolBuildError,
    },
    #[error("writing to stdout: {0}")]
    Stdout(std::io::Error),
    #[error("writing report to {path}: {source}")]
    Report {
        path: String,
        source: std::io::Error,
    },
}

type Result<T> = std::result::Result<T, CliError>;

fn usage<T>(message: impl Into<String>) -> Result<T> {
    Err(CliError::Usage(message.into()))
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    Verbose,
    Version,
    Help,
    MinSize(usize),
    Passes(Passes),
    Exact,
    Threads(NonZeroUsize),
    TimeLimit(Duration),
    Prefix(String),
    MergeRatio(f64),
    LoadCsv(PathBuf),
    LoadDimacs(PathBuf),
    LoadGroups(PathBuf),
    LoadParams(PathBuf),
    Find,
    MaxClique,
    HuntClique(Duration),
    Build,
    Merge,
    Prune,
    Sort,
    Rename,
    WriteCsv(PathBuf),
    ReportFormat(Format),
    ReportOrder(Order),
    Report(PathBuf),
}

/// Carry out the actions given by command line arguments, which should not
/// include the program name. All are checked before any are carried out.
pub fn run(args: impl IntoIterator<Item = OsString>) -> Result<()> {
    let actions = parse(args)?;
    if actions.is_empty() {
        return usage(format!("no options given\n\n{USAGE}"));
    }
    let mut session = Session::default();
    for action in actions {
        if matches!(action, Action::Version) {
            return print(concat!(
                "cliquetool version ",
                env!("CARGO_PKG_VERSION"),
                "\n"
            ));
        }
        if matches!(action, Action::Help) {
            return print(USAGE);
        }
        session.apply(action)?;
    }
    if session.unsaved {
        log::warn!("Warning: final data was not saved to a file.");
    }
    Ok(())
}

fn print(text: &str) -> Result<()> {
    std::io::stdout()
        .write_all(text.as_bytes())
        .map_err(CliError::Stdout)
}

fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Vec<Action>> {
    let mut args = args.into_iter();
    let mut actions = Vec::new();
    while let Some(arg) = args.next() {
        let Some(name) = arg.to_str() else {
            return usage(format!("unrecognized option: {}", arg.display()));
        };
        actions.push(parse_action(name, &mut args)?);
    }
    let count = |matches: fn(&Action) -> bool| actions.iter().filter(|a| matches(a)).count();
    if count(|a| matches!(a, Action::LoadCsv(_) | Action::LoadDimacs(_))) > 1 {
        return usage("only one input file can be specified");
    }
    if count(|a| matches!(a, Action::LoadParams(_))) > 1 {
        return usage("only one group parameter file can be specified");
    }
    Ok(actions)
}

fn parse_action(name: &str, args: &mut impl Iterator<Item = OsString>) -> Result<Action> {
    let mut value = |what: &str| match args.next() {
        Some(value) => Ok(value),
        None => usage(format!("option {name} requires {what}")),
    };
    Ok(match name {
        "-v" | "-verbose" => Action::Verbose,
        "-version" => Action::Version,
        "-h" | "-help" | "--help" => Action::Help,
        "-minsize" => Action::MinSize(parse_value(name, value("an integer")?)?),
        "-passes" => Action::Passes(match parse_value::<i64>(name, value("an integer")?)? {
            ..=0 => Passes::UntilDone,
            limit => Passes::AtMost(limit.try_into().unwrap_or(u32::MAX)),
        }),
        "-exact" => Action::Exact,
        "-t" | "-threads" => {
            let threads: NonZeroUsize = parse_value(name, value("an integer")?)?;
            if threads.get() > MAX_THREADS {
                return usage(format!("option {name} must be at most {MAX_THREADS}"));
            }
            Action::Threads(threads)
        }
        "-timelimit" => Action::TimeLimit(parse_time(name, value("a number of seconds")?)?),
        "-prefix" => Action::Prefix(parse_value(name, value("a string")?)?),
        "-i" | "-infile" => Action::LoadCsv(value("a filename")?.into()),
        "-loadgroupcsv" => Action::LoadGroups(value("a filename")?.into()),
        "-f" | "-find" => Action::Find,
        "-maxclique" => Action::MaxClique,
        "-huntclique" => Action::HuntClique(parse_time(name, value("a number of seconds")?)?),
        "-b" => Action::Build,
        "-p" => Action::LoadParams(value("a filename")?.into()),
        "-merge" => Action::Merge,
        "-prune" => Action::Prune,
        "-sort" => Action::Sort,
        "-rename" => Action::Rename,
        "-writecsv" => Action::WriteCsv(value("a filename")?.into()),
        "-html" => Action::ReportFormat(Format::Html),
        "-markdown" => Action::ReportFormat(Format::Markdown),
        "-reportbysize" => Action::ReportOrder(Order::Size),
        "-reportbyconcern" => Action::ReportOrder(Order::Concern),
        "-verify" | "-report" => Action::Report(value("a filename")?.into()),
        // These have always accepted any suffix, such as -params.
        _ if name.starts_with("-dimacs") => Action::LoadDimacs(value("a filename")?.into()),
        _ if name.starts_with("-param") => Action::LoadParams(value("a filename")?.into()),
        _ if name.starts_with("-build") => Action::Build,
        _ if name.starts_with("-mergeparam") => {
            let ratio: f64 = parse_value(name, value("a decimal")?)?;
            if !(ratio > 0.0 && ratio <= 1.0) {
                return usage(format!("option {name} must be above 0 and at most 1"));
            }
            Action::MergeRatio(ratio)
        }
        _ => return usage(format!("unrecognized option: {name}")),
    })
}

fn parse_value<T: std::str::FromStr>(name: &str, value: OsString) -> Result<T> {
    match value.to_str().and_then(|v| v.parse().ok()) {
        Some(parsed) => Ok(parsed),
        None => usage(format!("invalid value for {name}: {}", value.display())),
    }
}

fn parse_time(name: &str, value: OsString) -> Result<Duration> {
    let seconds: f64 = parse_value(name, value)?;
    if !(seconds > 0.0 && seconds <= MAX_SECONDS) {
        return usage(format!(
            "option {name} must be above 0 and at most {MAX_SECONDS}"
        ));
    }
    Ok(Duration::from_secs_f64(seconds))
}

/// A number that is different each time the program runs.
fn new_seed() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    // Only the lowest bits matter, as the rest hardly change.
    now.map_or(0, |since| since.as_nanos() as u64)
}

/// The settings and data that actions work on.
struct Session {
    min_size: usize,
    passes: Passes,
    /// Find every clique, whatever `passes` is.
    exact: bool,
    /// All processors are used if this is not set.
    threads: Option<NonZeroUsize>,
    /// How long -maxclique can take.
    time_limit: Option<Duration>,
    prefix: String,
    merge_ratio: f64,
    format: Format,
    order: Order,
    graph: Option<Graph>,
    params: Option<GroupParams>,
    groups: Vec<Group>,
    /// Groups have changed since they were last written.
    unsaved: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            min_size: 3,
            passes: Passes::AtMost(1),
            exact: false,
            threads: None,
            time_limit: None,
            prefix: "cliquetool".into(),
            merge_ratio: DEFAULT_MERGE_RATIO,
            format: Format::Markdown,
            order: Order::Size,
            graph: None,
            params: None,
            groups: Vec::new(),
            unsaved: false,
        }
    }
}

impl Session {
    fn apply(&mut self, action: Action) -> Result<()> {
        match action {
            Action::Verbose => log::set_max_level(log::max_level().increment_severity()),
            // Handled by the caller, since they end the program.
            Action::Version | Action::Help => {}
            Action::MinSize(size) => self.min_size = size,
            Action::Passes(passes) => self.passes = passes,
            Action::Exact => self.exact = true,
            Action::Threads(threads) => self.threads = Some(threads),
            Action::TimeLimit(limit) => self.time_limit = Some(limit),
            Action::Prefix(prefix) => self.prefix = prefix,
            Action::MergeRatio(ratio) => self.merge_ratio = ratio,
            Action::ReportFormat(format) => self.format = format,
            Action::ReportOrder(order) => self.order = order,
            Action::LoadCsv(path) => self.set_graph(read_csv_graph(&path)?, &path)?,
            Action::LoadDimacs(path) => self.set_graph(read_dimacs_graph(&path)?, &path)?,
            Action::LoadParams(path) => self.params = Some(GroupParams::read(&path)?),
            Action::LoadGroups(path) => self.load_groups(&path)?,
            Action::Find => {
                let graph = self.graph("-find")?;
                let groups = self.with_threads(|| {
                    if self.exact {
                        find_all_cliques(graph, self.min_size)
                    } else {
                        find_cliques(graph, self.min_size, self.passes)
                    }
                })?;
                self.set_groups(groups);
            }
            Action::MaxClique => self.find_largest()?,
            Action::HuntClique(time) => self.hunt(time)?,
            Action::Build => {
                let (graph, params) = (self.graph("-build")?, self.params("-build")?);
                let groups = build_groups(graph, self.groups("-build")?.to_vec(), params);
                self.set_groups(groups);
            }
            Action::Merge => {
                let groups = merge_groups(self.groups("-merge")?.to_vec(), self.merge_ratio);
                self.set_groups(groups);
            }
            Action::Prune => {
                let (graph, params) = (self.graph("-prune")?, self.params("-prune")?);
                let groups = self.groups("-prune")?.to_vec();
                self.set_groups(prune_groups(graph, groups, params, self.min_size));
            }
            Action::Sort => self.groups = sort_by_size(self.groups("-sort")?.to_vec()),
            Action::Rename => {
                let groups = rename_groups(self.groups("-rename")?.to_vec(), &self.prefix);
                self.set_groups(groups);
            }
            Action::WriteCsv(path) => {
                let graph = self.graph("-writecsv")?;
                let written = write_groups(&path, graph, self.groups("-writecsv")?, self.min_size)?;
                log::info!(
                    "Wrote {} groups (largest is {}) to {}",
                    written.groups,
                    written.largest,
                    path.display()
                );
                self.unsaved = false;
            }
            Action::Report(path) => self.report(&path)?,
        }
        Ok(())
    }

    /// Find the largest clique.
    fn find_largest(&mut self) -> Result<()> {
        let graph = self.graph("-maxclique")?;
        let largest = self.with_threads(|| find_largest_clique(graph, self.time_limit))?;
        let size = largest.members.len();
        if largest.is_proven {
            log::info!("The largest clique has {size} nodes.");
        } else {
            log::warn!("Out of time. The largest clique found has {size} nodes, but there may be a larger one.");
        }
        self.use_largest(largest)
    }

    /// Spend some time looking for as large a clique as possible.
    fn hunt(&mut self, time: Duration) -> Result<()> {
        let graph = self.graph("-huntclique")?;
        let largest = self.with_threads(|| hunt_for_clique(graph, time, new_seed()))?;
        let size = largest.members.len();
        if largest.is_proven {
            log::info!("The largest clique has {size} nodes.");
        } else {
            log::info!("The largest clique found has {size} nodes, but there may be a larger one.");
        }
        self.use_largest(largest)
    }

    /// Print the names of the members of a clique, and make it the only group.
    fn use_largest(&mut self, largest: LargestClique) -> Result<()> {
        let graph = self.graph("-maxclique")?;
        let names: Vec<&str> = largest.members.iter().map(|&id| graph.name(id)).collect();
        print(&(names.join("\n") + "\n"))?;
        if !self.groups.is_empty() {
            log::warn!(
                "Warning: discarding previously found {} groups",
                self.groups.len()
            );
        }
        self.groups = vec![Group::new("cliquetoolMax", largest.members)];
        self.unsaved = false;
        Ok(())
    }

    /// Run something with the chosen number of threads.
    fn with_threads<T: Send>(&self, run: impl FnOnce() -> T + Send) -> Result<T> {
        let Some(threads) = self.threads else {
            return Ok(run());
        };
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads.get())
            .build()
            .map_err(|source| CliError::Threads { threads, source })?;
        Ok(pool.install(run))
    }

    fn graph(&self, option: &str) -> Result<&Graph> {
        match &self.graph {
            Some(graph) => Ok(graph),
            None => usage(format!(
                "load a graph with -infile or -dimacsinfile before using {option}"
            )),
        }
    }

    fn params(&self, option: &str) -> Result<&GroupParams> {
        match &self.params {
            Some(params) => Ok(params),
            None => usage(format!(
                "load a group parameter file with -param before using {option}"
            )),
        }
    }

    fn groups(&self, option: &str) -> Result<&[Group]> {
        if self.groups.is_empty() {
            return usage(format!(
                "there are no groups for {option}; use -find or -loadgroupcsv first, \
                 or a smaller -minsize"
            ));
        }
        Ok(&self.groups)
    }

    fn set_graph(&mut self, graph: Graph, path: &Path) -> Result<()> {
        if graph.is_empty() {
            return usage(format!("no linked nodes found in {}", path.display()));
        }
        log::info!("Loaded {} nodes from {}.", graph.len(), path.display());
        for id in graph.node_ids() {
            log::trace!(
                "Node #{id}: name='{}', links={:?}",
                graph.name(id),
                graph.links(id)
            );
        }
        self.graph = Some(graph);
        Ok(())
    }

    fn set_groups(&mut self, groups: Vec<Group>) {
        self.groups = groups;
        self.unsaved = true;
    }

    fn load_groups(&mut self, path: &Path) -> Result<()> {
        let groups = read_groups(path, self.graph("-loadgroupcsv")?)?;
        if !self.groups.is_empty() {
            log::warn!(
                "Warning: discarding previously found {} groups",
                self.groups.len()
            );
        }
        log::info!("Loaded {} groups from {}", groups.len(), path.display());
        self.groups = groups;
        self.unsaved = false;
        Ok(())
    }

    fn report(&self, path: &Path) -> Result<()> {
        let graph = self.graph("-verify")?;
        let text = report::render(graph, self.groups("-verify")?, self.format, self.order);
        let written = if path == Path::new("-") {
            std::io::stdout().write_all(text.as_bytes())
        } else {
            std::fs::write(path, text)
        };
        written.map_err(|source| CliError::Report {
            path: path.display().to_string(),
            source,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_all(args: &[&str]) -> Result<Vec<Action>> {
        parse(args.iter().map(OsString::from))
    }

    #[test]
    fn options_keep_their_order() {
        assert_eq!(
            parse_all(&["-minsize", "5", "-find", "-minsize", "8", "-sort"]).unwrap(),
            [
                Action::MinSize(5),
                Action::Find,
                Action::MinSize(8),
                Action::Sort
            ]
        );
    }

    #[test]
    fn aliases_and_prefixes_are_accepted() {
        for name in ["-p", "-param", "-params", "-parameter"] {
            assert_eq!(
                parse_all(&[name, "f"]).unwrap(),
                [Action::LoadParams("f".into())]
            );
        }
        for name in ["-mergeparam", "-mergeparams", "-mergeparameter"] {
            assert_eq!(
                parse_all(&[name, "0.7"]).unwrap(),
                [Action::MergeRatio(0.7)]
            );
        }
        assert_eq!(
            parse_all(&["-dimacs", "f"]).unwrap(),
            [Action::LoadDimacs("f".into())]
        );
    }

    #[test]
    fn zero_or_negative_passes_mean_until_done() {
        for (value, passes) in [
            ("0", Passes::UntilDone),
            ("-1", Passes::UntilDone),
            ("3", Passes::AtMost(3)),
        ] {
            assert_eq!(
                parse_all(&["-passes", value]).unwrap(),
                [Action::Passes(passes)]
            );
        }
    }

    #[test]
    fn bad_options_are_rejected() {
        for args in [
            &["-bogus"][..],
            &["-minsize"],
            &["-minsize", "x"],
            &["-minsize", "-1"],
            &["-t"],
            &["-t", "0"],
            &["-t", "1025"],
            &["-timelimit", "0"],
            &["-timelimit", "-1"],
            &["-timelimit", "NaN"],
            &["-timelimit", "x"],
            &["-huntclique"],
            &["-huntclique", "0"],
            &["-huntclique", "x"],
            &["-threads", "-1"],
            &["-mergeparam", "70"],
            &["-mergeparam", "0"],
            &["-mergeparam", "NaN"],
            &["-i", "a", "-dimacs", "b"],
            &["-p", "a", "-p", "b"],
        ] {
            assert!(parse_all(args).is_err(), "{args:?}");
        }
    }
}
