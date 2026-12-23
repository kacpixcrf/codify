#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchMatchRange {
    pub start_char: usize,
    pub end_char: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionRange {
    pub start_char: usize,
    pub end_char: usize,
}
