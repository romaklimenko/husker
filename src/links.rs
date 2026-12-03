//! Web addresses in task text, drawn as terminal hyperlinks (OSC 8).
//!
//! Each cell of an address opens and closes its own hyperlink. Ratatui writes
//! only the cells that changed since the last frame, so a hyperlink opened in
//! one cell and closed in another could stay open over unrelated text.

use std::num::NonZeroU16;
use std::ops::Range;

use ratatui::buffer::{Buffer, CellDiffOption, CellWidth};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_segmentation::UnicodeSegmentation;

/// Checked in order, so `https://` wins over `http://`.
const SCHEMES: [&str; 2] = ["https://", "http://"];

/// Ends an OSC 8 hyperlink.
const CLOSE: &str = "\x1b]8;;\x1b\\";

/// Returns the byte ranges of the web addresses in `text`, in order.
///
/// An address starts with `http://` or `https://` in any letter case, at the
/// start of the text or after a character that is not a letter or digit. It
/// ends before whitespace, a control character, `<`, `>`, `"`, or a backtick.
/// Trailing punctuation and unmatched closing brackets are left out.
pub(crate) fn find_links(text: &str) -> Vec<Range<usize>> {
    let mut links = Vec::new();
    let mut previous = None;
    let mut skip_to = 0;
    for (start, character) in text.char_indices() {
        let after_word = previous.is_some_and(char::is_alphanumeric);
        previous = Some(character);
        if start < skip_to || after_word {
            continue;
        }
        let Some(scheme) = SCHEMES.iter().find(|scheme| {
            text.get(start..start + scheme.len())
                .is_some_and(|candidate| candidate.eq_ignore_ascii_case(scheme))
        }) else {
            continue;
        };
        let length = text[start..]
            .find(ends_address)
            .unwrap_or(text.len() - start);
        let address = trim_address(&text[start..start + length]);
        if address.len() > scheme.len() {
            links.push(start..start + address.len());
            skip_to = start + address.len();
        }
    }
    links
}

fn ends_address(character: char) -> bool {
    character.is_whitespace()
        || character.is_control()
        || matches!(character, '<' | '>' | '"' | '`')
}

/// Removes trailing punctuation and closing brackets without an opening match.
fn trim_address(mut address: &str) -> &str {
    const BRACKETS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
    // Count each bracket once and update the counts while trimming, so a long
    // run of closing brackets takes linear time.
    let mut counts = BRACKETS.map(|(open, close)| {
        (
            address.matches(open).count(),
            address.matches(close).count(),
        )
    });
    while let Some(last) = address.chars().next_back() {
        let remove = match BRACKETS.iter().position(|(_, close)| *close == last) {
            Some(pair) => {
                let (opens, closes) = &mut counts[pair];
                let unmatched = *closes > *opens;
                *closes -= usize::from(unmatched);
                unmatched
            }
            None => matches!(last, '.' | ',' | ':' | ';' | '!' | '?' | '\'' | '*'),
        };
        if !remove {
            break;
        }
        address = &address[..address.len() - last.len_utf8()];
    }
    address
}

/// The OSC 8 target of `address`: every byte outside `!` to `~` is
/// percent-encoded, because OSC 8 allows only those bytes.
fn hyperlink_target(address: &str) -> String {
    let mut target = String::with_capacity(address.len());
    for byte in address.bytes() {
        if (0x21..=0x7e).contains(&byte) {
            target.push(char::from(byte));
        } else {
            target.push_str(&format!("%{byte:02X}"));
        }
    }
    target
}

/// Starts an OSC 8 hyperlink to `target`. The `id` is the same for every cell
/// of one target, so terminals can highlight the whole address on hover.
fn open_sequence(target: &str) -> String {
    // FNV-1a gives the same id in every build and on every computer.
    let hash = target
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    format!("\x1b]8;id=husker-{hash:016x};{target}\x1b\\")
}

/// The source byte range and first display column of each glyph of `text`,
/// in the cells where Ratatui draws a `Line` of it. Ratatui leaves out
/// graphemes that contain a control character, such as a tab.
pub(crate) fn plain_glyphs(text: &str) -> impl Iterator<Item = (Range<usize>, usize)> + '_ {
    let mut column = 0;
    text.grapheme_indices(true)
        .filter(|(_, glyph)| !glyph.contains(char::is_control))
        .map(move |(start, glyph)| {
            let glyph_column = column;
            column += usize::from(glyph.cell_width());
            (start..start + glyph.len(), glyph_column)
        })
}

/// The web addresses of one text, with the OSC 8 sequence that opens each.
/// Build it once per text and mark every row drawn from that text with it.
pub(crate) struct Links<'a> {
    text: &'a str,
    ranges: Vec<Range<usize>>,
    opens: Vec<String>,
}

impl<'a> Links<'a> {
    /// The addresses at `ranges` in `text`. The ranges are sorted and do not
    /// overlap, as `find_links` returns them.
    pub(crate) fn new(text: &'a str, ranges: Vec<Range<usize>>) -> Self {
        let opens = ranges
            .iter()
            .map(|range| open_sequence(&hyperlink_target(&text[range.clone()])))
            .collect();
        Self {
            text,
            ranges,
            opens,
        }
    }

    /// Every address in `text`.
    pub(crate) fn find(text: &'a str) -> Self {
        Self::new(text, find_links(text))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// The index of the address that contains all of `bytes`.
    fn containing(&self, bytes: &Range<usize>) -> Option<usize> {
        let index = self
            .ranges
            .partition_point(|range| range.end <= bytes.start);
        self.ranges
            .get(index)
            .filter(|range| range.start <= bytes.start && bytes.end <= range.end)
            .map(|_| index)
    }

    /// Marks the cells of one screen row that show an address as underlined
    /// OSC 8 hyperlinks to the whole address.
    ///
    /// `glyphs` gives the byte range in the text and the display column of
    /// each glyph drawn on the row, in column order. The widget scrolled the
    /// row by `scroll` columns. A cell is marked only when it shows the
    /// expected glyph, so a glyph that the widget drew differently stays plain.
    pub(crate) fn mark(
        &self,
        buffer: &mut Buffer,
        row: Rect,
        scroll: usize,
        glyphs: impl IntoIterator<Item = (Range<usize>, usize)>,
    ) {
        if self.is_empty() {
            return;
        }
        // The column drawn at `row.x`. Ratatui's `Paragraph` draws a wide glyph
        // that the scroll cuts in full at the left edge, which moves the rest of
        // the row right.
        let mut first_column = None;
        for (bytes, column) in glyphs {
            let glyph = &self.text[bytes.clone()];
            let width = glyph.cell_width();
            if width == 0 {
                continue;
            }
            let first = match first_column {
                Some(first) => first,
                None if column + usize::from(width) <= scroll => continue,
                None => *first_column.insert(column.min(scroll)),
            };
            let Some(index) = self.containing(&bytes) else {
                continue;
            };
            let column = column - first;
            if column + usize::from(width) > usize::from(row.width) {
                continue;
            }
            let Some(cell) = buffer.cell_mut((row.x + column as u16, row.y)) else {
                continue;
            };
            if cell.symbol() != glyph {
                continue;
            }
            let forced = NonZeroU16::new(width).expect("the width is not zero");
            cell.set_symbol(&format!("{}{glyph}{CLOSE}", self.opens[index]))
                .set_diff_option(CellDiffOption::ForcedWidth(forced))
                .set_style(Style::default().add_modifier(Modifier::UNDERLINED));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::widgets::{Paragraph, Widget};

    fn addresses(text: &str) -> Vec<&str> {
        find_links(text)
            .into_iter()
            .map(|range| &text[range])
            .collect()
    }

    #[test]
    fn finds_http_and_https_addresses_in_any_letter_case() {
        assert_eq!(
            addresses("Read https://example.com/a and HTTP://Example.com/B?x=1#top"),
            ["https://example.com/a", "HTTP://Example.com/B?x=1#top"]
        );
        assert_eq!(addresses("https://example.com"), ["https://example.com"]);
        assert_eq!(
            addresses("a\thttps://a.dk\nhttps://b.dk<c>\"https://c.dk\"`https://d.dk`"),
            [
                "https://a.dk",
                "https://b.dk",
                "https://c.dk",
                "https://d.dk"
            ]
        );
    }

    #[test]
    fn leaves_out_trailing_punctuation_and_unmatched_brackets() {
        assert_eq!(
            addresses("(see https://example.com/a.)"),
            ["https://example.com/a"]
        );
        assert_eq!(
            addresses(
                "Read https://en.wikipedia.org/wiki/Rust_(programming_language), then decide"
            ),
            ["https://en.wikipedia.org/wiki/Rust_(programming_language)"]
        );
        assert_eq!(
            addresses("[docs](https://example.com/docs) **https://b.dk/x**!?"),
            ["https://example.com/docs", "https://b.dk/x"]
        );
        assert_eq!(
            addresses("{https://example.com/{id}} 'https://c.dk/';"),
            ["https://example.com/{id}", "https://c.dk/"]
        );
    }

    #[test]
    fn ignores_schemes_inside_words_and_empty_addresses() {
        assert!(addresses("xhttps://example.com").is_empty());
        assert!(addresses("æhttps://example.com").is_empty());
        assert!(addresses("https:// and http://. and https").is_empty());
        assert!(addresses("mailto:anna@example.com ftp://example.com www.example.com").is_empty());
        assert_eq!(
            addresses("https://a.dkhttps://b.dk"),
            ["https://a.dkhttps://b.dk"]
        );
    }

    #[test]
    fn keeps_non_ascii_text_and_encodes_the_target() {
        let text = "Æbler: https://da.wikipedia.org/wiki/Æble.";
        assert_eq!(addresses(text), ["https://da.wikipedia.org/wiki/Æble"]);
        assert_eq!(
            hyperlink_target("https://da.wikipedia.org/wiki/Æble"),
            "https://da.wikipedia.org/wiki/%C3%86ble"
        );
        assert_eq!(
            hyperlink_target("https://example.com/a%20b?q=1;2"),
            "https://example.com/a%20b?q=1;2"
        );
    }

    /// One row of `text` drawn by a `Paragraph` scrolled by `scroll` columns.
    fn drawn(text: &str, width: u16, scroll: u16) -> Buffer {
        let area = Rect::new(0, 0, width, 1);
        let mut buffer = Buffer::empty(area);
        Paragraph::new(text)
            .scroll((0, scroll))
            .render(area, &mut buffer);
        buffer
    }

    fn marked(text: &str, width: u16, scroll: u16) -> Buffer {
        let mut buffer = drawn(text, width, scroll);
        Links::find(text).mark(
            &mut buffer,
            Rect::new(0, 0, width, 1),
            usize::from(scroll),
            plain_glyphs(text),
        );
        buffer
    }

    /// The glyphs of the cells that link to `target`, from left to right.
    fn linked(buffer: &Buffer, target: &str) -> String {
        let open = open_sequence(target);
        (0..buffer.area.width)
            .filter_map(|x| {
                let symbol = buffer[(x, 0)].symbol();
                symbol
                    .strip_prefix(open.as_str())
                    .and_then(|rest| rest.strip_suffix(CLOSE))
                    .map(str::to_owned)
            })
            .collect()
    }

    #[test]
    fn marks_each_cell_with_its_own_hyperlink_and_a_shared_id() {
        let buffer = marked("Go https://a.dk now", 20, 0);
        let open = open_sequence("https://a.dk");
        assert!(open.starts_with("\x1b]8;id=husker-"));
        assert!(open.ends_with(";https://a.dk\x1b\\"));
        for (x, glyph) in "https://a.dk".chars().enumerate() {
            let cell = &buffer[(3 + x as u16, 0)];
            assert_eq!(cell.symbol(), format!("{open}{glyph}{CLOSE}"));
            assert_eq!(
                cell.diff_option,
                CellDiffOption::ForcedWidth(NonZeroU16::new(1).unwrap())
            );
            assert!(cell.modifier.contains(Modifier::UNDERLINED));
        }
        for x in (0..3).chain(15..20) {
            let cell = &buffer[(x, 0)];
            assert_eq!(cell.symbol().len(), 1);
            assert_eq!(cell.diff_option, CellDiffOption::None);
            assert!(!cell.modifier.contains(Modifier::UNDERLINED));
        }
    }

    #[test]
    fn links_cut_off_and_wide_glyphs_to_the_whole_address() {
        let target = "https://%E4%BE%8B.dk/x";
        // The row is cut off after `https://例`.
        let buffer = marked("https://例.dk/x", 10, 0);
        assert_eq!(linked(&buffer, target), "https://例");
        assert_eq!(
            buffer[(8, 0)].diff_option,
            CellDiffOption::ForcedWidth(NonZeroU16::new(2).unwrap())
        );
        // A scroll of 9 cuts `例`. The paragraph draws it in full at the left edge.
        let buffer = marked("https://例.dk/x", 10, 9);
        assert_eq!(linked(&buffer, target), "例.dk/x");
        assert!(buffer[(2, 0)].symbol().ends_with(&format!(".{CLOSE}")));
    }

    #[test]
    fn a_scroll_that_cuts_a_wide_glyph_before_an_address_moves_its_cells() {
        let text = "日本 https://a.dk/x";
        for scroll in 0..=4 {
            let buffer = marked(text, 30, scroll);
            assert_eq!(
                linked(&buffer, "https://a.dk/x"),
                "https://a.dk/x",
                "scroll {scroll}"
            );
        }
        // Column 10 is the `:` after `https`.
        let buffer = marked(text, 30, 10);
        assert_eq!(linked(&buffer, "https://a.dk/x"), "://a.dk/x");
    }

    #[test]
    fn leaves_cells_that_show_another_glyph_plain() {
        let text = "https://a.dk";
        let mut buffer = drawn("https://b.dk", 12, 0);
        Links::find(text).mark(&mut buffer, Rect::new(0, 0, 12, 1), 0, plain_glyphs(text));
        assert_eq!(buffer[(8, 0)].symbol(), "b");
        assert!(buffer[(0, 0)].symbol().starts_with("\x1b]8;"));
    }

    #[test]
    fn plain_glyphs_skip_control_characters_like_ratatui() {
        let glyphs: Vec<_> = plain_glyphs("a\t界b").collect();
        assert_eq!(glyphs, [(0..1, 0), (2..5, 1), (5..6, 3)]);
    }

    #[test]
    fn trimming_many_closing_brackets_takes_linear_time() {
        let text = format!("https://a.dk/{}", ")".repeat(50_000));
        let started = std::time::Instant::now();
        assert_eq!(addresses(&text), ["https://a.dk/"]);
        assert!(started.elapsed() < std::time::Duration::from_millis(500));
    }
}
