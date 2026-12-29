//! Many small pictures on a few textures. A graphics card may take only so many of them: a Mac with an Intel processor
//! stood still with a drawing of 2000 shapes, each on a texture of its own.

use egui::{Color32, ColorImage, Context, Rect, TextureHandle, TextureId, TextureOptions, pos2};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// The most pixels a picture may have to share a texture, and how long the sides of that are at most.
const PIXELS: usize = 512 * 512;
const SIDE: usize = 2048;

/// How many a list keeps, and not more after one has scrolled through thousands.
pub const LISTED: usize = 200;

/// A texture that's divided into cells of the same size.
struct Sheet {
    texture: TextureHandle,
    cell: [usize; 2],
    across: usize,
    cells: usize,
    free: RefCell<Vec<usize>>,
}

/// The ones in use. Each goes away with the last picture on it.
#[derive(Default)]
pub struct Sheets(Vec<Weak<Sheet>>);

/// A cell with a picture, which is free again once this is dropped.
pub struct Place {
    sheet: Rc<Sheet>,
    at: usize,
    size: [usize; 2],
}

impl Drop for Place {
    fn drop(&mut self) {
        self.sheet.free.borrow_mut().push(self.at);
    }
}

/// Where a picture is.
pub enum Picture {
    Own(TextureHandle),
    Shared(Place),
}

impl Picture {
    pub fn id(&self) -> TextureId {
        match self {
            Picture::Own(t) => t.id(),
            Picture::Shared(p) => p.sheet.texture.id(),
        }
    }

    /// The part of the texture that it takes.
    pub fn uv(&self) -> Rect {
        let Picture::Shared(p) = self else { return Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)) };
        let ([x, y], [w, h]) = (p.sheet.corner(p.at), p.sheet.texture.resolution());
        let at = |x: usize, y: usize| pos2(x as f32 / w as f32, y as f32 / h as f32);
        Rect::from_min_max(at(x + 1, y + 1), at(x + 1 + p.size[0], y + 1 + p.size[1]))
    }
}

impl Sheet {
    fn corner(&self, at: usize) -> [usize; 2] {
        [at % self.across * self.cell[0], at / self.across * self.cell[1]]
    }
}

/// The side of the cell for something this long: 32, 48, 64, 96, 128 and so on.
fn step(long: usize) -> usize {
    let mut side = 32;
    while side < long {
        side = if side.is_power_of_two() { side / 2 * 3 } else { side / 3 * 4 };
    }
    side
}

impl Sheets {
    /// Puts a picture on one of them, if it's small enough.
    pub fn place(&mut self, ctx: &Context, image: &ColorImage, max_side: usize) -> Option<Place> {
        let [w, h] = image.resolution();
        let (cell, side) = ([step(w + 2), step(h + 2)], SIDE.min(max_side));
        if cell[0] * cell[1] > PIXELS || cell[0].max(cell[1]) > side {
            return None;
        }
        self.0.retain(|s| s.strong_count() > 0);
        let alike = || self.0.iter().filter_map(Weak::upgrade).filter(|s| s.cell == cell);
        let sheet = alike().find(|s| !s.free.borrow().is_empty()).unwrap_or_else(|| {
            // the more there are, the larger the next one
            let many = alike().map(|s| s.cells).sum::<usize>().clamp(16, 256);
            let across = ((many * cell[1]) as f64 / cell[0] as f64).sqrt().round() as usize;
            let across = across.clamp(1, side / cell[0]);
            let down = many.div_ceil(across).clamp(1, side / cell[1]);
            let empty = ColorImage::filled([across * cell[0], down * cell[1]], Color32::TRANSPARENT);
            let texture = ctx.load_texture("shapes", empty, TextureOptions::LINEAR);
            let cells = across * down;
            Rc::new(Sheet { texture, cell, across, cells, free: RefCell::new((0..cells).rev().collect()) })
        });
        if !self.0.iter().any(|s| s.as_ptr() == Rc::as_ptr(&sheet)) {
            self.0.push(Rc::downgrade(&sheet));
        }
        let at = sheet.free.borrow_mut().pop()?;
        // with an empty line around it, or it would have a bit of its neighbours at the edges
        let mut framed = ColorImage::filled([w + 2, h + 2], Color32::TRANSPARENT);
        for y in 0..h {
            let to = (y + 1) * (w + 2) + 1;
            framed.pixels_mut()[to..to + w].copy_from_slice(&image.pixels()[y * w..(y + 1) * w]);
        }
        sheet.texture.clone().set_partial(sheet.corner(at), framed, TextureOptions::LINEAR);
        Some(Place { sheet, at, size: [w, h] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_share_textures_without_touching() {
        let ctx = Context::default();
        let count = || ctx.tex_manager().read().num_allocated();
        let (mut sheets, before) = (Sheets::default(), count());
        let image = |w, h| ColorImage::filled([w, h], Color32::RED);
        let mut places: Vec<Place> = vec![];
        for i in 0..3000 {
            places.push(sheets.place(&ctx, &image(1 + i * 7 % 300, 1 + i * 13 % 200), 2048).unwrap());
        }
        assert!(count() - before < 250, "{}", count() - before);
        // each has its own cell, and room around the picture
        let mut taken = std::collections::HashSet::new();
        for p in &places {
            assert!(taken.insert((p.sheet.texture.id(), p.at)));
            let ([x, y], [w, h]) = (p.sheet.corner(p.at), p.sheet.texture.resolution());
            assert!(p.size[0] + 2 <= p.sheet.cell[0] && p.size[1] + 2 <= p.sheet.cell[1]);
            assert!(x + p.sheet.cell[0] <= w && y + p.sheet.cell[1] <= h && w.max(h) <= 2048);
        }
        // a free one is used again, and nothing stays once all are gone
        let many = count();
        places.truncate(1500);
        for i in 1500..3000 {
            places.push(sheets.place(&ctx, &image(1 + i * 7 % 300, 1 + i * 13 % 200), 2048).unwrap());
        }
        assert!(count() <= many + 20, "{} {many}", count());
        places.clear();
        assert_eq!(count(), before);
        assert!(sheets.place(&ctx, &image(600, 600), 2048).is_none(), "a large one gets its own");
        assert!(sheets.place(&ctx, &image(1500, 100), 2048).is_some());
        assert!(sheets.place(&ctx, &image(1500, 100), 1024).is_none());
    }

    #[test]
    fn steps_grow() {
        assert_eq!([1, 32, 33, 49, 65, 97, 129, 200, 2048].map(step), [32, 32, 48, 64, 96, 128, 192, 256, 2048]);
    }
}
