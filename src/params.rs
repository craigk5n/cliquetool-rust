use std::collections::BTreeMap;
use std::path::Path;

use crate::{Error, Result};

/// Absorbs floating point error, so 0.7 of 10 nodes is 7 links and not 8.
const ROUNDING_TOLERANCE: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Requirement {
    density: f64,
    min_links: usize,
}

/// How many links a node needs to belong to a group, by group size.
///
/// The file format is one `size requirement` pair per line, where the
/// requirement is a density (up to 1.0) or a number of links (above 1.0).
/// Lines starting with `#` are comments.
#[derive(Debug, Clone, PartialEq)]
pub struct GroupParams {
    requirements: BTreeMap<usize, Requirement>,
}

impl GroupParams {
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).map_err(|e| Error::io(path, e))?;
        let mut requirements = BTreeMap::new();
        for (i, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (size, requirement) = parse_line(line).map_err(|message| Error::Params {
                path: path.to_path_buf(),
                line: i + 1,
                message,
            })?;
            requirements.insert(size, requirement);
        }
        if requirements.is_empty() {
            return Err(Error::EmptyParams {
                path: path.to_path_buf(),
            });
        }
        Ok(Self { requirements })
    }

    /// The fewest links to other members that a member of a group of this size
    /// may have.
    ///
    /// Sizes above the largest one listed use that entry's density. Other
    /// unlisted sizes require a link to every other member.
    pub fn min_links(&self, group_size: usize) -> usize {
        if let Some(requirement) = self.requirements.get(&group_size) {
            return requirement.min_links;
        }
        match self.requirements.last_key_value() {
            Some((&largest, requirement)) if group_size > largest => {
                links_for_density(requirement.density, group_size)
            }
            _ => group_size.saturating_sub(1),
        }
    }
}

fn parse_line(line: &str) -> std::result::Result<(usize, Requirement), String> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    let [size, value] = fields[..] else {
        return Err(format!("expected 2 values, found {}", fields.len()));
    };
    let size: usize = size
        .parse()
        .ok()
        .filter(|&size| size > 0)
        .ok_or_else(|| format!("invalid group size '{size}'"))?;
    let value: f64 = value
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite() && *v >= 0.0)
        .ok_or_else(|| format!("invalid density or link count '{value}'"))?;
    let density = if value > 1.0 {
        value / size as f64
    } else {
        value
    };
    let min_links = links_for_density(density, size);
    Ok((size, Requirement { density, min_links }))
}

fn links_for_density(density: f64, group_size: usize) -> usize {
    let links = (density * group_size as f64 - ROUNDING_TOLERANCE).ceil();
    (links as usize).min(group_size.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(name: &str) -> GroupParams {
        GroupParams::read(Path::new(name)).unwrap()
    }

    fn assert_links(params: &GroupParams, expected: &[(usize, usize)]) {
        for &(size, links) in expected {
            assert_eq!(params.min_links(size), links, "group size {size}");
        }
    }

    #[test]
    fn reads_densities() {
        // The Go version required 7 links at size 10 because it rounded 0.600
        // up as a 32-bit float. The file's own comments say 10 x 0.6 is 6.
        assert_links(
            &read("testdata/test_params.txt"),
            &[(2, 1), (3, 2), (4, 3), (9, 6), (10, 6), (13, 7), (16, 8)],
        );
    }

    #[test]
    fn reads_link_counts() {
        assert_links(
            &read("testdata/test_params2.txt"),
            &[(2, 1), (3, 2), (4, 3), (9, 6), (10, 7), (13, 7), (16, 8)],
        );
    }

    #[test]
    fn sizes_above_the_largest_use_its_density() {
        assert_links(&read("testdata/test_params.txt"), &[(17, 9), (40, 20)]);
    }

    #[test]
    fn count_and_equivalent_density_agree() {
        for size in 2..200 {
            for links in 2..size {
                let density = links as f64 / size as f64;
                let (_, a) = parse_line(&format!("{size} {links}")).unwrap();
                let (_, b) = parse_line(&format!("{size} {density}")).unwrap();
                assert_eq!((a.min_links, b.min_links), (links, links));
            }
        }
    }

    #[test]
    fn rejects_bad_lines() {
        for line in ["5", "5 1 2", "x 1", "0 1", "5 x", "5 -1", "5 NaN"] {
            assert!(parse_line(line).is_err(), "{line}");
        }
    }

    #[test]
    fn missing_file_is_an_error() {
        assert!(matches!(
            GroupParams::read(Path::new("testdata/none.txt")),
            Err(Error::Io { .. })
        ));
    }
}
