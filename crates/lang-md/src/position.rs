//! Byte offsets to lines and columns, and the text with code blanked out.

use std::ops::Range;

use archagent_core::doc::Span;

pub(crate) struct Masked {
    pub text: String,
    /// The offset each line starts at.
    starts: Vec<usize>,
}

impl Masked {
    pub fn new(src: &str) -> Self {
        let starts = std::iter::once(0).chain(src.match_indices('\n').map(|(i, _)| i + 1)).collect();
        Self { text: src.to_string(), starts }
    }

    fn offset(&self, line: usize, column: usize) -> usize {
        let start = self.starts.get(line.saturating_sub(1)).copied().unwrap_or(self.text.len());
        start.saturating_add(column).min(self.text.len())
    }

    /// The bytes of a span, widened to character boundaries.
    pub fn range(&self, span: Span) -> Range<usize> {
        let mut from = self.offset(span.line as usize, (span.column as usize).saturating_sub(1));
        let mut to = self.offset(span.end_line as usize, span.end_column as usize).max(from);
        while !self.text.is_char_boundary(from) {
            from -= 1;
        }
        while !self.text.is_char_boundary(to) {
            to += 1;
        }
        from..to
    }

    /// Blanks the bytes, keeping line breaks and so every position.
    pub fn blank(&mut self, range: Range<usize>) {
        let blanked: String = self.text[range.clone()]
            .chars()
            .flat_map(|c| std::iter::repeat_n(if c == '\n' { '\n' } else { ' ' }, c.len_utf8()))
            .collect();
        self.text.replace_range(range, &blanked);
    }

    pub fn span(&self, range: Range<usize>) -> Span {
        let at = |offset: usize| {
            let line = self.starts.partition_point(|s| *s <= offset);
            let column = offset - self.starts[line.saturating_sub(1)] + 1;
            (u32::try_from(line).unwrap_or(u32::MAX), u32::try_from(column).unwrap_or(u32::MAX))
        };
        let ((line, column), (end_line, end_column)) =
            (at(range.start), at(range.end.saturating_sub(1).max(range.start)));
        Span { line, column, end_line, end_column }
    }
}
