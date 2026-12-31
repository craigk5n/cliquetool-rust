//! Reading graphs, and reading and writing groups.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use crate::{Error, Graph, Group, NodeId, Result};

/// What [`write_groups`] wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteSummary {
    pub groups: usize,
    pub largest: usize,
}

/// Read a graph from a CSV file with no header, where each line is the names
/// of two linked nodes. Other lines are skipped with a warning.
pub fn read_csv_graph(path: &Path) -> Result<Graph> {
    read_graph(path, |line| Some(split_csv_line(line)))
}

/// Read a graph from a file in DIMACS ASCII format. Only edge lines, such as
/// `e 1 2`, are used.
pub fn read_dimacs_graph(path: &Path) -> Result<Graph> {
    read_graph(path, |line| {
        let mut fields = line.split_whitespace().map(str::to_owned);
        (fields.next()? == "e").then(|| fields.collect())
    })
}

/// Read links from each line for which `names` returns something.
fn read_graph(path: &Path, names: impl Fn(&str) -> Option<Vec<String>>) -> Result<Graph> {
    let mut graph = Graph::new();
    let mut skipped = 0;
    for line in read_lines(path)? {
        if names(&line).is_some_and(|names| !add_named_link(&mut graph, &names)) {
            skipped += 1;
        }
    }
    warn_skipped(skipped, path);
    Ok(graph)
}

/// Read groups from a file written by [`write_groups`]. Members that are not
/// in the graph are skipped with a warning.
pub fn read_groups(path: &Path, graph: &Graph) -> Result<Vec<Group>> {
    let mut groups: Vec<Group> = Vec::new();
    let mut positions: HashMap<String, usize> = HashMap::new();
    let mut seen: HashSet<(usize, NodeId)> = HashSet::new();
    let mut skipped = 0;
    for (i, line) in read_lines(path)?.iter().enumerate() {
        let fields = split_csv_line(line);
        if i == 0 && fields == ["group", "member"] {
            continue;
        }
        let [group_name, member] = &fields[..] else {
            skipped += 1;
            continue;
        };
        let Some(id) = graph.id_of(member) else {
            log::warn!("Warning: group {group_name} member '{member}' is not in the graph");
            continue;
        };
        let position = *positions.entry(group_name.clone()).or_insert_with(|| {
            groups.push(Group::new(group_name.as_str(), Vec::new()));
            groups.len() - 1
        });
        if seen.insert((position, id)) {
            groups[position].members.push(id);
        }
    }
    warn_skipped(skipped, path);
    Ok(groups)
}

/// Write groups with at least `min_size` members to a CSV file, one line per
/// member.
pub fn write_groups(
    path: &Path,
    graph: &Graph,
    groups: &[Group],
    min_size: usize,
) -> Result<WriteSummary> {
    let file = File::create(path).map_err(|e| Error::io(path, e))?;
    let mut file = BufWriter::new(file);
    file.write_all(b"group,member\n\n")
        .map_err(|e| Error::io(path, e))?;
    let mut writer = csv::Writer::from_writer(file);
    let mut summary = WriteSummary {
        groups: 0,
        largest: 0,
    };
    for group in groups.iter().filter(|g| g.len() >= min_size) {
        for &id in &group.members {
            writer
                .write_record([group.name.as_str(), graph.name(id)])
                .map_err(|e| Error::csv(path, e))?;
        }
        summary.groups += 1;
        summary.largest = summary.largest.max(group.len());
    }
    writer.flush().map_err(|e| Error::io(path, e))?;
    Ok(summary)
}

/// The lines of a file that are not blank. Lines that are not UTF-8 are read as
/// Latin-1, which older data files often use.
fn read_lines(path: &Path) -> Result<Vec<String>> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    Ok(bytes
        .split(|&b| b == b'\n')
        .map(|line| match std::str::from_utf8(line) {
            Ok(text) => text.trim().to_owned(),
            Err(_) => {
                let text: String = line.iter().copied().map(char::from).collect();
                text.trim().to_owned()
            }
        })
        .filter(|line| !line.is_empty())
        .collect())
}

/// Split a line into fields. Each line is parsed separately so that a stray
/// quote cannot affect the lines after it.
fn split_csv_line(line: &str) -> Vec<String> {
    split_simple_line(line)
        .or_else(|| split_quoted_line(line))
        .unwrap_or_else(|| {
            line.split(',')
                .map(|field| field.trim().trim_matches('"').to_owned())
                .collect()
        })
}

/// Split a line whose fields are each unquoted or plainly quoted, or return
/// `None` if it needs the full CSV parser, which is slow to set up per line.
fn split_simple_line(line: &str) -> Option<Vec<String>> {
    line.split(',')
        .map(|field| {
            let text = field
                .strip_prefix('"')
                .and_then(|rest| rest.strip_suffix('"'))
                .unwrap_or(field);
            (!text.contains('"')).then(|| text.trim().to_owned())
        })
        .collect()
}

/// Split a line using the full CSV rules, or return `None` if its quotes are
/// unbalanced.
fn split_quoted_line(line: &str) -> Option<Vec<String>> {
    if line.matches('"').count() % 2 != 0 {
        return None;
    }
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .trim(csv::Trim::All)
        .buffer_capacity(line.len())
        .from_reader(line.as_bytes());
    let record = reader.records().next()?.ok()?;
    Some(record.iter().map(str::to_owned).collect())
}

/// Returns false unless there are exactly two names.
fn add_named_link(graph: &mut Graph, names: &[String]) -> bool {
    let [a, b] = names else {
        return false;
    };
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let a = graph.add_node(a);
    let b = graph.add_node(b);
    graph.add_link(a, b);
    true
}

fn warn_skipped(count: usize, path: &Path) {
    if count > 0 {
        log::warn!(
            "Warning: skipped {count} invalid lines in {}",
            path.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_lines_are_split_leniently() {
        for (line, fields) in [
            ("a,b", &["a", "b"][..]),
            ("\"a, b\" , c", &["a, b", "c"]),
            ("\"a \"\"x\"\"\",b", &["a \"x\"", "b"]),
            ("\"a,b", &["a", "b"]),
            ("a,", &["a", ""]),
        ] {
            assert_eq!(split_csv_line(line), fields, "{line}");
        }
    }

    #[test]
    fn simple_lines_split_the_same_as_with_the_full_parser() {
        for line in [
            "a,b",
            r#""a","b""#,
            r#""a b",c"#,
            r#"" a ", b "#,
            r#""",b"#,
            r#""a","b","c""#,
        ] {
            let simple = split_simple_line(line);
            assert!(simple.is_some(), "{line}");
            assert_eq!(simple, split_quoted_line(line), "{line}");
        }
    }

    #[test]
    fn unusual_lines_are_left_to_the_full_parser() {
        for line in [r#""a, b",c"#, r#""a ""x""",b"#, r#""a,b"#, r#"a, "b""#] {
            assert_eq!(split_simple_line(line), None, "{line}");
        }
        assert_eq!(split_csv_line(r#""a, b",c"#), ["a, b", "c"]);
        assert_eq!(split_csv_line(r#""a ""x""",b"#), [r#"a "x""#, "b"]);
    }
}
