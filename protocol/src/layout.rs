//! Where the host's windows are in the picture, so that the client can hide the desktop behind them.
//!
//! The layout travels at the start of the frame it describes ([`PacketHeader::has_layout`]), whole each
//! time: a lost frame leaves nothing to catch up. Sizes are in stream pixels. Numbers are big-endian:
//!
//! | Bytes | Field |
//! |---|---|
//! | 0..4 | length of what follows, before the picture |
//! | 4..6 | number of windows, then 9 bytes each: x, y, width, height (16 bits), corner radius (8 bits) |
//! | 1 | 1 if the pointer follows, else 0 |
//! | 12 | the pointer's x, y, width, height, then the columns and rows of its mask (16 bits) |
//! | rest | the mask's opacity, row by row, in runs: length (1 to 255), value |
//!
//! [`PacketHeader::has_layout`]: crate::packet::PacketHeader::has_layout

const WINDOW_LEN: usize = 9;
const CURSOR_LEN: usize = 12;
/// Larger than any pointer Windows draws: a bound on what a frame can make the client allocate.
const MAX_CURSOR_PIXELS: usize = 1024 * 1024;
/// Below the largest texture of any GPU: the client makes one of the mask.
const MAX_CURSOR_SIDE: u16 = 4096;

/// A rectangle of the stream; it can go past the picture's edges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub x: i16,
    pub y: i16,
    pub width: u16,
    pub height: u16,
}

impl Area {
    pub fn right(&self) -> i32 {
        i32::from(self.x) + i32::from(self.width)
    }

    pub fn bottom(&self) -> i32 {
        i32::from(self.y) + i32::from(self.height)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostWindow {
    pub area: Area,
    /// 0 for a window with square corners: maximized, snapped, or the taskbar.
    pub radius: u8,
}

impl HostWindow {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let Area { x: left, y: top, .. } = self.area;
        (f64::from(left)..f64::from(self.area.right())).contains(&x)
            && (f64::from(top)..f64::from(self.area.bottom())).contains(&y)
    }

    /// Whether this window hides all of `area`, its rounded corners aside.
    pub fn covers(&self, area: &Area) -> bool {
        let radius = i32::from(self.radius);
        i32::from(self.area.x) + radius <= i32::from(area.x)
            && i32::from(self.area.y) + radius <= i32::from(area.y)
            && self.area.right() - radius >= area.right()
            && self.area.bottom() - radius >= area.bottom()
    }
}

/// Where the pointer is opaque. The picture already has the pointer: this only tells which pixels to keep.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorMask {
    columns: u16,
    rows: u16,
    runs: Vec<u8>,
}

impl CursorMask {
    /// `opacity`: one byte per pixel, row by row; `None` if there are not `columns` × `rows` of them.
    pub fn new(columns: u16, rows: u16, opacity: impl IntoIterator<Item = u8>) -> Option<Self> {
        let mut runs: Vec<u8> = Vec::new();
        let mut pixels = 0;
        for value in opacity {
            pixels += 1;
            match runs.as_mut_slice() {
                [.., length @ ..=254, last] if *last == value => *length += 1,
                _ => runs.extend([1, value]),
            }
        }
        is_mask_size(columns, rows, pixels).then_some(Self { columns, rows, runs })
    }

    fn read(columns: u16, rows: u16, runs: &[u8]) -> Option<Self> {
        let (pairs, rest) = runs.as_chunks::<2>();
        let pixels: usize = pairs.iter().map(|[length, _]| usize::from(*length)).sum();
        (rest.is_empty() && is_mask_size(columns, rows, pixels)).then(|| Self { columns, rows, runs: runs.to_vec() })
    }

    pub fn size(&self) -> (u16, u16) {
        (self.columns, self.rows)
    }

    /// One byte per pixel, row by row.
    pub fn opacity(&self) -> Vec<u8> {
        let (pairs, _) = self.runs.as_chunks::<2>();
        pairs.iter().flat_map(|[length, value]| std::iter::repeat_n(*value, usize::from(*length))).collect()
    }
}

fn is_mask_size(columns: u16, rows: u16, pixels: usize) -> bool {
    let is_whole = pixels == usize::from(columns) * usize::from(rows);
    is_whole && columns.max(rows) <= MAX_CURSOR_SIDE && (1..=MAX_CURSOR_PIXELS).contains(&pixels)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostCursor {
    pub area: Area,
    pub mask: CursorMask,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    /// From front to back.
    pub windows: Vec<HostWindow>,
    /// Absent when hidden or entirely over a window.
    pub cursor: Option<HostCursor>,
}

impl Layout {
    pub fn write_to(&self, out: &mut Vec<u8>) {
        let start = out.len();
        out.extend_from_slice(&[0; 4]);
        let windows = &self.windows[..self.windows.len().min(usize::from(u16::MAX))];
        out.extend_from_slice(&(windows.len() as u16).to_be_bytes());
        for window in windows {
            write_area(&window.area, out);
            out.push(window.radius);
        }
        out.push(u8::from(self.cursor.is_some()));
        if let Some(cursor) = &self.cursor {
            write_area(&cursor.area, out);
            out.extend_from_slice(&cursor.mask.columns.to_be_bytes());
            out.extend_from_slice(&cursor.mask.rows.to_be_bytes());
            out.extend_from_slice(&cursor.mask.runs);
        }
        let len = (out.len() - start - 4) as u32;
        out[start..start + 4].copy_from_slice(&len.to_be_bytes());
    }

    /// Takes the layout off the start of a frame's `data`, which then starts with the picture.
    /// `None`, and `data` untouched, if it is not a layout.
    pub fn take_from(data: &mut Vec<u8>) -> Option<Self> {
        let (len, rest) = data.split_first_chunk::<4>()?;
        let len = usize::try_from(u32::from_be_bytes(*len)).ok()?;
        let layout = Self::read(rest.get(..len)?)?;
        data.drain(..4 + len);
        Some(layout)
    }

    fn read(bytes: &[u8]) -> Option<Self> {
        let (count, bytes) = bytes.split_first_chunk::<2>()?;
        let count = usize::from(u16::from_be_bytes(*count));
        let (windows, bytes) = bytes.split_at_checked(count * WINDOW_LEN)?;
        let (windows, _) = windows.as_chunks::<WINDOW_LEN>();
        let windows =
            windows.iter().map(|[area @ .., radius]| HostWindow { area: read_area(area), radius: *radius }).collect();
        let cursor = match bytes.split_first()? {
            (0, []) => None,
            (1, cursor) => Some(read_cursor(cursor)?),
            _ => return None,
        };
        Some(Self { windows, cursor })
    }
}

fn write_area(area: &Area, out: &mut Vec<u8>) {
    out.extend_from_slice(&area.x.to_be_bytes());
    out.extend_from_slice(&area.y.to_be_bytes());
    out.extend_from_slice(&area.width.to_be_bytes());
    out.extend_from_slice(&area.height.to_be_bytes());
}

fn read_area(&[x0, x1, y0, y1, w0, w1, h0, h1]: &[u8; 8]) -> Area {
    Area {
        x: i16::from_be_bytes([x0, x1]),
        y: i16::from_be_bytes([y0, y1]),
        width: u16::from_be_bytes([w0, w1]),
        height: u16::from_be_bytes([h0, h1]),
    }
}

fn read_cursor(bytes: &[u8]) -> Option<HostCursor> {
    let ([area @ .., c0, c1, r0, r1], runs) = bytes.split_first_chunk::<CURSOR_LEN>()?;
    let mask = CursorMask::read(u16::from_be_bytes([*c0, *c1]), u16::from_be_bytes([*r0, *r1]), runs)?;
    Some(HostCursor { area: read_area(area), mask })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PICTURE: [u8; 5] = [0, 0, 0, 1, 64];

    fn sample() -> Layout {
        let opacity: Vec<u8> = (0..32 * 32).map(|index| if index % 32 < index / 32 { 255 } else { 0 }).collect();
        Layout {
            windows: vec![
                HostWindow { area: Area { x: -40, y: 20, width: 800, height: 600 }, radius: 8 },
                HostWindow { area: Area { x: 0, y: 1032, width: 3840, height: 48 }, radius: 0 },
            ],
            cursor: Some(HostCursor {
                area: Area { x: 1900, y: -3, width: 32, height: 32 },
                mask: CursorMask::new(32, 32, opacity).unwrap(),
            }),
        }
    }

    fn frame(layout: &Layout) -> Vec<u8> {
        let mut data = Vec::new();
        layout.write_to(&mut data);
        data.extend_from_slice(&PICTURE);
        data
    }

    #[test]
    fn comes_off_the_frame_it_describes() {
        for layout in [sample(), Layout { cursor: None, ..sample() }, Layout::default()] {
            let mut data = frame(&layout);
            assert_eq!(Layout::take_from(&mut data), Some(layout));
            assert_eq!(data, PICTURE);
        }
    }

    #[test]
    fn a_cut_or_foreign_block_is_refused_and_left_in_place() {
        let whole = frame(&sample());
        for len in 0..whole.len() - PICTURE.len() {
            let mut cut = whole[..len].to_vec();
            assert_eq!(Layout::take_from(&mut cut), None);
            assert_eq!(cut.len(), len);
        }
        assert_eq!(Layout::take_from(&mut PICTURE.to_vec()), None);
        assert_eq!(Layout::take_from(&mut vec![255; 64]), None);
    }

    #[test]
    fn a_mask_survives_its_runs() {
        let opacity: Vec<u8> = (0..60 * 20).map(|index| if index < 700 { 0 } else { (index % 7) as u8 }).collect();
        let mask = CursorMask::new(60, 20, opacity.iter().copied()).unwrap();
        assert_eq!(mask.opacity(), opacity);
        assert_eq!(CursorMask::new(60, 21, opacity), None);
        assert_eq!(CursorMask::new(0, 0, []), None);
    }

    #[test]
    fn a_mask_no_texture_can_hold_is_refused() {
        assert!(CursorMask::read(60, 1, &[60, 255]).is_some());
        assert_eq!(CursorMask::read(0, 0, &[]), None);
        assert_eq!(CursorMask::read(0, 5000, &[]), None);
        assert_eq!(CursorMask::read(MAX_CURSOR_SIDE + 1, 1, &[241, 255].repeat(17)), None);
        assert_eq!(CursorMask::new(1, MAX_CURSOR_SIDE + 1, [255; 4097]), None);
    }

    #[test]
    fn a_window_covers_what_its_corners_do_not_uncover() {
        let area = Area { x: 100, y: 100, width: 200, height: 200 };
        assert!(HostWindow { area, radius: 0 }.covers(&area));
        assert!(!HostWindow { area, radius: 8 }.covers(&area));
        assert!(HostWindow { area, radius: 8 }.covers(&Area { x: 108, y: 108, width: 184, height: 184 }));
        assert!(!HostWindow { area, radius: 0 }.covers(&Area { x: 99, ..area }));
        let window = HostWindow { area, radius: 8 };
        assert!(window.contains(100.0, 299.9) && !window.contains(300.0, 200.0) && !window.contains(99.9, 200.0));
    }
}
