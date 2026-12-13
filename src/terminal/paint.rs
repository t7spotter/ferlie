use crossterm::{cursor::MoveTo, queue, terminal::Clear};
use ratatui::{
    backend::{Backend, ClearType, WindowSize},
    buffer::{Buffer, Cell, CellDiffOption},
    layout::{Position, Size},
};
use ratatui_crossterm::CrosstermBackend;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io::{self, Write},
    iter, mem,
    rc::Rc,
};
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
pub(super) struct RightToLeftRows {
    previous: BTreeMap<u16, Rc<[Cell]>>,
    repaint: BTreeMap<u16, Rc<[Cell]>>,
}

impl RightToLeftRows {
    pub(super) fn prepare(&mut self, buffer: &Buffer) {
        self.repaint.clear();
        let mut previous = mem::take(&mut self.previous);
        let width = usize::from(buffer.area.width);
        if width == 0 {
            return;
        }

        for (index, cells) in buffer.content.chunks_exact(width).enumerate() {
            let row = buffer.area.y + index as u16;
            let before = previous.remove(&row);
            if cells
                .iter()
                .any(|cell| cell.symbol().chars().any(right_to_left))
            {
                let row_cells = if let Some(before) = before.filter(|old| old.as_ref() == cells) {
                    before
                } else {
                    let cells: Rc<[Cell]> = cells.into();
                    self.repaint.insert(row, Rc::clone(&cells));
                    cells
                };
                self.previous.insert(row, row_cells);
            } else if before.is_some() {
                self.repaint.insert(row, cells.into());
            }
        }
    }
}

fn right_to_left(ch: char) -> bool {
    // Include the Hebrew and Arabic script blocks and their presentation forms.
    matches!(ch, '\u{0590}'..='\u{08ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

pub(super) struct Screen<W: Write> {
    terminal: CrosstermBackend<W>,
    cursor: Position,
    rows: Rc<RefCell<RightToLeftRows>>,
}

impl<W: Write> Screen<W> {
    pub(super) fn new(writer: W) -> Self {
        Self {
            terminal: CrosstermBackend::new(writer),
            cursor: Position::ORIGIN,
            rows: Rc::default(),
        }
    }

    pub(super) fn rows(&self) -> Rc<RefCell<RightToLeftRows>> {
        Rc::clone(&self.rows)
    }
}

impl<W: Write> Backend for Screen<W> {
    type Error = io::Error;

    fn draw<'a, I>(&mut self, content: I) -> io::Result<()>
    where
        I: Iterator<Item = (u16, u16, &'a Cell)>,
    {
        let rows = self.rows.borrow();
        self.terminal
            .draw(content.filter(|(_, y, _)| !rows.repaint.contains_key(y)))?;
        for (&y, cells) in &rows.repaint {
            // Width and direction can be interpreted differently by the emulator.
            // Clear stale cells, then anchor punctuation separately from Unicode runs.
            queue!(
                self.terminal,
                MoveTo(0, y),
                Clear(crossterm::terminal::ClearType::CurrentLine)
            )?;
            let mut column = 0;
            let mut cells = iter::from_fn(|| {
                let cell = cells.get(column)?;
                let x = column as u16;
                column += cell.symbol().width().max(1);
                Some((x, y, cell))
            })
            .filter(|(_, _, cell)| cell.diff_option != CellDiffOption::Skip)
            .peekable();

            while let Some((_, _, cell)) = cells.peek() {
                let ascii = cell.symbol().is_ascii();
                // Each backend draw starts with an absolute cursor move.
                self.terminal.draw(iter::from_fn(|| {
                    cells.next_if(|(_, _, cell)| cell.symbol().is_ascii() == ascii)
                }))?;
            }
        }
        Ok(())
    }

    fn hide_cursor(&mut self) -> io::Result<()> {
        self.terminal.hide_cursor()
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.terminal.show_cursor()
    }

    fn get_cursor_position(&mut self) -> io::Result<Position> {
        // Ferlie owns the alternate screen and sets its cursor explicitly.
        // Fullscreen clears and resizes must also work on PTYs that cannot answer DSR.
        Ok(self.cursor)
    }

    fn set_cursor_position<P: Into<Position>>(&mut self, position: P) -> io::Result<()> {
        self.cursor = position.into();
        self.terminal.set_cursor_position(self.cursor)
    }

    fn clear(&mut self) -> io::Result<()> {
        self.clear_region(ClearType::All)
    }

    fn clear_region(&mut self, clear_type: ClearType) -> io::Result<()> {
        *self.rows.borrow_mut() = RightToLeftRows::default();
        self.terminal.clear_region(clear_type)
    }

    fn size(&self) -> io::Result<Size> {
        self.terminal.size()
    }

    fn window_size(&mut self) -> io::Result<WindowSize> {
        self.terminal.window_size()
    }

    fn flush(&mut self) -> io::Result<()> {
        Backend::flush(&mut self.terminal)
    }
}

impl<W: Write> Write for Screen<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.terminal.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Write::flush(&mut self.terminal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{layout::Rect, style::Style};

    #[test]
    fn right_to_left_edits_repaint_unchanged_punctuation_at_its_column() {
        let empty = Buffer::empty(Rect::new(0, 0, 16, 2));
        let mut first = empty.clone();
        first.set_string(0, 0, "x = \"نام\",", Style::default());
        let mut second = first.clone();
        second[(5, 0)].set_symbol("ک");
        assert_eq!(first.diff(&second).len(), 1);

        let mut bytes = Vec::new();
        {
            let mut screen = Screen::new(&mut bytes);
            screen.rows().borrow_mut().prepare(&first);
            screen.draw(empty.diff(&first).into_iter()).unwrap();
            screen.rows().borrow_mut().prepare(&second);
            screen.draw(first.diff(&second).into_iter()).unwrap();
            screen.rows().borrow_mut().prepare(&second);
            screen.draw(iter::empty()).unwrap();
        }
        let output = String::from_utf8(bytes).unwrap();
        assert_eq!(output.matches("\x1b[1;9H\",").count(), 2, "{output:?}");
        assert_eq!(output.matches("\x1b[2K").count(), 2, "{output:?}");
    }
}
