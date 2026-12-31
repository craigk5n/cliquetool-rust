//! A minimal document that can be written as either Markdown or HTML.

use std::fmt::Write;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy)]
pub struct Column {
    pub title: &'static str,
    pub align: Align,
    /// Narrower cells are padded to this width in Markdown.
    pub width: usize,
    /// Longer cells are cut to this many characters in Markdown.
    pub max_length: usize,
}

pub const fn column(title: &'static str, align: Align, width: usize) -> Column {
    Column {
        title,
        align,
        width,
        max_length: usize::MAX,
    }
}

impl Column {
    pub const fn cut_to(self, max_length: usize) -> Self {
        Self { max_length, ..self }
    }
}

#[derive(Debug, Clone)]
pub enum Block {
    Heading(u8, String),
    Text(String),
    Table {
        columns: Vec<Column>,
        rows: Vec<Vec<String>>,
    },
}

pub struct Document {
    pub title: &'static str,
    pub blocks: Vec<Block>,
}

impl Document {
    pub fn to_markdown(&self) -> String {
        let mut out = format!("# {}\n", self.title);
        for block in &self.blocks {
            out.push('\n');
            match block {
                Block::Heading(level, text) => {
                    let marks = "#".repeat(usize::from(*level));
                    push_line(&mut out, format_args!("{marks} {text}"));
                }
                Block::Text(text) => push_line(&mut out, format_args!("{text}")),
                Block::Table { columns, rows } => {
                    let titles = columns.iter().map(|c| c.title);
                    let rules = columns.iter().map(|c| match c.align {
                        Align::Left => "---",
                        Align::Right => "---:",
                    });
                    markdown_row(&mut out, columns, titles);
                    markdown_row(&mut out, columns, rules);
                    for row in rows {
                        markdown_row(&mut out, columns, row.iter().map(String::as_str));
                    }
                }
            }
        }
        out
    }

    pub fn to_html(&self) -> String {
        let title = escape_html(self.title);
        let mut out = format!(
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
             <title>{title}</title>\n</head>\n<body>\n<h1>{title}</h1>\n"
        );
        for block in &self.blocks {
            match block {
                Block::Heading(level, text) => {
                    let text = escape_html(text);
                    push_line(&mut out, format_args!("<h{level}>{text}</h{level}>"));
                }
                Block::Text(text) => {
                    push_line(&mut out, format_args!("<p>{}</p>", escape_html(text)));
                }
                Block::Table { columns, rows } => {
                    out.push_str("<table>\n<thead>\n");
                    html_row(&mut out, "th", columns, columns.iter().map(|c| c.title));
                    out.push_str("</thead>\n<tbody>\n");
                    for row in rows {
                        html_row(&mut out, "td", columns, row.iter().map(String::as_str));
                    }
                    out.push_str("</tbody>\n</table>\n");
                }
            }
        }
        out.push_str("</body>\n</html>\n");
        out
    }
}

fn push_line(out: &mut String, line: std::fmt::Arguments) {
    writeln!(out, "{line}").expect("writing to a String cannot fail");
}

fn markdown_row<'a>(out: &mut String, columns: &[Column], cells: impl Iterator<Item = &'a str>) {
    for (column, cell) in columns.iter().zip(cells) {
        let cell: String = cell.chars().take(column.max_length).collect();
        let cell = cell.replace('|', "\\|");
        write!(out, "| {cell:>width$} ", width = column.width)
            .expect("writing to a String cannot fail");
    }
    out.push_str("|\n");
}

fn html_row<'a>(
    out: &mut String,
    tag: &str,
    columns: &[Column],
    cells: impl Iterator<Item = &'a str>,
) {
    out.push_str("<tr>");
    for (column, cell) in columns.iter().zip(cells) {
        let style = match column.align {
            Align::Left => "",
            Align::Right => " style=\"text-align: right\"",
        };
        write!(out, "<{tag}{style}>{}</{tag}>", escape_html(cell.trim()))
            .expect("writing to a String cannot fail");
    }
    out.push_str("</tr>\n");
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> Document {
        Document {
            title: "T",
            blocks: vec![
                Block::Heading(2, "A & B".into()),
                Block::Table {
                    columns: vec![
                        column("Name", Align::Left, 6).cut_to(5),
                        column("N", Align::Right, 3),
                    ],
                    rows: vec![vec!["x|<y>zzz".into(), "1".into()]],
                },
                Block::Text("end".into()),
            ],
        }
    }

    #[test]
    fn markdown_is_padded_escaped_and_separated_by_blank_lines() {
        assert_eq!(
            document().to_markdown(),
            "# T\n\n## A & B\n\n|   Name |   N |\n|    --- | ---: |\n| x\\|<y> |   1 |\n\nend\n"
        );
    }

    #[test]
    fn html_is_escaped_and_every_tag_is_closed() {
        let html = document().to_html();
        assert!(html.contains("<h2>A &amp; B</h2>"));
        assert!(html.contains("<td>x|&lt;y&gt;zzz</td><td style=\"text-align: right\">1</td>"));
        for tag in ["html", "body", "table", "thead", "tbody", "tr", "th", "td"] {
            let opened = html.matches(&format!("<{tag}>")).count()
                + html.matches(&format!("<{tag} ")).count();
            assert_eq!(opened, html.matches(&format!("</{tag}>")).count(), "{tag}");
        }
    }
}
