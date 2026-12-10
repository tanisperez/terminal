//! Images placed by programs with the Kitty graphics protocol (#78). libghostty-vt receives,
//! decodes and stores them, and says where each placement sits in the viewport; this module
//! turns them into plain data for the window: the pixels as RGBA, decoded once per image, and
//! where to draw them.

use std::collections::HashMap;
use std::sync::Arc;

use ghostty_vt::Terminal;
use ghostty_vt::kitty::graphics::{Compression, ImageFormat, PlacementIterator};

/// The pixels of one image, as RGBA with 8 bits per channel.
#[derive(Debug)]
pub struct Picture {
    /// The image's id in the terminal.
    pub id: u32,
    /// Changes when the program sends other pixels under the same id.
    pub generation: u64,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

/// Two pictures are the same image when their id and generation are: the pixels are not
/// compared.
impl PartialEq for Picture {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.generation == other.generation
    }
}

impl Eq for Picture {}

/// Where a placement is drawn against the cells, from its z-index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageLayer {
    /// Under the cells' own backgrounds.
    BelowBackground,
    /// Over the backgrounds, under the text.
    BelowText,
    /// Over the text.
    AboveText,
}

impl ImageLayer {
    /// The layer of a placement at `z`, as the protocol splits it.
    pub fn of(z: i32) -> Self {
        if z < i32::MIN / 2 {
            Self::BelowBackground
        } else if z < 0 {
            Self::BelowText
        } else {
            Self::AboveText
        }
    }
}

/// One image placed on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    /// The pixels.
    pub picture: Arc<Picture>,
    /// The cell of its top left corner in the viewport; the row is negative when the top of
    /// the image scrolled above it.
    pub col: i32,
    pub row: i32,
    /// Offset of the image inside that cell, in the terminal's cell pixels.
    pub x_offset: u32,
    pub y_offset: u32,
    /// Size it is drawn at, in the terminal's cell pixels.
    pub width: u32,
    pub height: u32,
    /// The part of the picture to draw, in its pixels: x, y, width, height.
    pub source: [u32; 4],
    /// Under or over the cells.
    pub layer: ImageLayer,
}

/// Reads the placements visible in the viewport, reusing the pictures already decoded.
#[derive(Debug, Default)]
pub(crate) struct Images {
    iterator: Option<PlacementIterator>,
    /// The decoded pictures by id.
    pictures: HashMap<u32, Arc<Picture>>,
    /// The storage's generation at the last read: placements and pixels are unchanged while
    /// it stays the same.
    generation: u64,
}

impl Images {
    /// The placements of `terminal` in the viewport. `moved` says whether the viewport changed
    /// (scrolled, resized, redrawn): placements move without the storage changing. `None`
    /// when nothing changed since the last read.
    pub(crate) fn read(&mut self, terminal: &Terminal, moved: bool) -> Option<Vec<Placement>> {
        let graphics = terminal.kitty_graphics().ok()?;
        let generation = graphics.generation().ok()?;
        if generation == self.generation && !moved {
            return None;
        }
        let first = self.generation == 0;
        self.generation = generation;
        if generation == 0 {
            // Never used: nothing to show, and no reason to keep an iterator.
            return (!first).then(Vec::new);
        }
        if self.iterator.is_none() {
            self.iterator = PlacementIterator::new().ok();
        }
        let iterator = self.iterator.as_mut()?;
        let mut iteration = iterator.update(&graphics).ok()?;
        let mut placements = Vec::new();
        let mut seen = Vec::new();
        while let Some(placement) = iteration.next() {
            let Ok(id) = placement.image_id() else {
                continue;
            };
            let Some(image) = graphics.image(id) else {
                continue;
            };
            let Ok(info) = placement.placement_render_info(&image, terminal) else {
                continue;
            };
            if !info.viewport_visible || info.pixel_width == 0 || info.pixel_height == 0 {
                continue;
            }
            let Ok(image_generation) = image.generation() else {
                continue;
            };
            let picture = match self.pictures.get(&id) {
                Some(picture) if picture.generation == image_generation => picture.clone(),
                _ => {
                    let (Ok(width), Ok(height), Ok(format), Ok(compression), Ok(data)) = (
                        image.width(),
                        image.height(),
                        image.format(),
                        image.compression(),
                        image.data(),
                    ) else {
                        continue;
                    };
                    if compression != Compression::None {
                        continue;
                    }
                    let Some(rgba) = to_rgba(format, width, height, data) else {
                        continue;
                    };
                    let picture = Arc::new(Picture {
                        id,
                        generation: image_generation,
                        width,
                        height,
                        rgba,
                    });
                    self.pictures.insert(id, picture.clone());
                    picture
                }
            };
            seen.push(id);
            placements.push(Placement {
                picture,
                col: info.viewport_col,
                row: info.viewport_row,
                x_offset: placement.x_offset().unwrap_or(0),
                y_offset: placement.y_offset().unwrap_or(0),
                width: info.pixel_width,
                height: info.pixel_height,
                source: [
                    info.source_x,
                    info.source_y,
                    info.source_width,
                    info.source_height,
                ],
                layer: ImageLayer::of(placement.z().unwrap_or(0)),
            });
        }
        // Pictures no longer placed on screen are decoded again if they come back.
        self.pictures.retain(|id, _| seen.contains(id));
        Some(placements)
    }
}

/// The pixels of an image of `format` as RGBA, or `None` when their length does not match
/// the size. PNG images are decoded by libghostty-vt into RGBA before they are stored.
pub(crate) fn to_rgba(
    format: ImageFormat,
    width: u32,
    height: u32,
    data: &[u8],
) -> Option<Vec<u8>> {
    let pixels = (width as usize).checked_mul(height as usize)?;
    let channels = match format {
        ImageFormat::Rgba | ImageFormat::Png => 4,
        ImageFormat::Rgb => 3,
        ImageFormat::GrayAlpha => 2,
        ImageFormat::Gray => 1,
        _ => return None,
    };
    if pixels == 0 || data.len() != pixels.checked_mul(channels)? {
        return None;
    }
    let rgba = match channels {
        4 => data.to_vec(),
        3 => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|&[r, g, b]| [r, g, b, 255])
            .collect(),
        2 => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|&[g, a]| [g, g, g, a])
            .collect(),
        _ => data.iter().flat_map(|&g| [g, g, g, 255]).collect(),
    };
    Some(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_follow_the_z_index() {
        assert_eq!(ImageLayer::of(i32::MIN), ImageLayer::BelowBackground);
        assert_eq!(ImageLayer::of(-1), ImageLayer::BelowText);
        assert_eq!(ImageLayer::of(0), ImageLayer::AboveText);
        assert_eq!(ImageLayer::of(5), ImageLayer::AboveText);
    }

    #[test]
    fn every_format_becomes_rgba() {
        assert_eq!(
            to_rgba(ImageFormat::Rgb, 2, 1, &[1, 2, 3, 4, 5, 6]),
            Some(vec![1, 2, 3, 255, 4, 5, 6, 255])
        );
        assert_eq!(
            to_rgba(ImageFormat::Gray, 2, 1, &[7, 8]),
            Some(vec![7, 7, 7, 255, 8, 8, 8, 255])
        );
        assert_eq!(
            to_rgba(ImageFormat::GrayAlpha, 1, 1, &[9, 10]),
            Some(vec![9, 9, 9, 10])
        );
        assert_eq!(
            to_rgba(ImageFormat::Rgba, 1, 1, &[1, 2, 3, 4]),
            Some(vec![1, 2, 3, 4])
        );
    }

    #[test]
    fn pixels_that_do_not_match_the_size_are_refused() {
        assert_eq!(to_rgba(ImageFormat::Rgb, 2, 2, &[1, 2, 3]), None);
        assert_eq!(to_rgba(ImageFormat::Rgba, 0, 0, &[]), None);
    }
}
