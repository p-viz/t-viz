use crossterm::style::Color;

pub struct CharCell {
    pub character: char,
    pub fg: Color,
    pub bg: Color,
}

impl Default for CharCell {
    fn default() -> Self {
        Self {
            character: ' ',
            fg: Color::White,
            bg: Color::Black,
        }
    }
}

pub struct CharGrid {
    cells: Vec<CharCell>,
    width: u32,
    height: u32,
}

impl CharGrid {
    pub fn new(width: u32, height: u32) -> Self {
        let count = (width as usize).saturating_mul(height as usize);
        let mut cells = Vec::with_capacity(count);
        for _ in 0..count {
            cells.push(CharCell::default());
        }
        Self {
            cells,
            width,
            height,
        }
    }

    pub fn get_mut(&mut self, x: u32, y: u32) -> Option<&mut CharCell> {
        if x < self.width && y < self.height {
            let idx = (y * self.width + x) as usize;
            self.cells.get_mut(idx)
        } else {
            None
        }
    }

    pub fn set_cell(&mut self, x: u32, y: u32, cell: CharCell) {
        if let Some(c) = self.get_mut(x, y) {
            *c = cell;
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn cells(&self) -> &[CharCell] {
        &self.cells
    }

    pub fn cells_mut(&mut self) -> &mut Vec<CharCell> {
        &mut self.cells
    }
}
