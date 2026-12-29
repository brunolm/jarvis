use std::sync::Arc;

use anyhow::Result;
use chrono::Local;

use crate::screen::{Shot, encode, name};
use crate::screen_capture::{Area, Picture, capture, monitors};

/// Grok finds small targets far less reliably in larger pictures than this.
const MAX_WIDTH: i32 = 1300;
const MAX_HEIGHT: i32 = 1100;
/// Wide enough that a button on a cut is whole in one of the pieces.
const OVERLAP: i32 = 100;

/// How every monitor looks right now at full size, cut into pieces that overlap a little.
pub fn take() -> Result<Vec<Shot>> {
    let monitors = monitors();
    let mut shots = Vec::new();
    for (index, monitor) in monitors.iter().enumerate() {
        let picture = capture(monitor, i32::MAX)?;
        let at = Local::now();
        let name = name(index, monitor, monitors.len());
        for (part, position) in parts(monitor.area.width, monitor.area.height) {
            let screen: Arc<str> = match position.as_str() {
                "" => name.as_str().into(),
                _ => format!("{name}, its {position} part").into(),
            };
            shots.push(Shot {
                screen,
                area: Area {
                    left: monitor.area.left + part.left,
                    top: monitor.area.top + part.top,
                    ..part
                },
                at,
                is_current: true,
                jpeg: encode(&crop(&picture, part))?,
            });
        }
    }
    Ok(shots)
}

/// The parts of a monitor, row by row from its top left, with names such as "top left".
fn parts(width: i32, height: i32) -> Vec<(Area, String)> {
    let columns = cut(width, MAX_WIDTH, "left", "right");
    let rows = cut(height, MAX_HEIGHT, "top", "bottom");
    let mut parts = Vec::new();
    for (top, bottom, row) in &rows {
        for (left, right, column) in &columns {
            let area = Area {
                left: *left,
                top: *top,
                width: right - left,
                height: bottom - top,
            };
            parts.push((area, format!("{row} {column}").trim().to_owned()));
        }
    }
    parts
}

/// The start, end, and name of each stretch.
fn cut(length: i32, max: i32, first: &str, last: &str) -> Vec<(i32, i32, String)> {
    let count = (length + max - 1) / max;
    let stretch = |index: i32| {
        let name = match index {
            _ if count == 1 => String::new(),
            0 => first.to_owned(),
            _ if index == count - 1 => last.to_owned(),
            _ if count == 3 => "middle".to_owned(),
            _ => format!("{first}-{}", index + 1),
        };
        let start = index * length / count - OVERLAP / 2;
        let end = (index + 1) * length / count + OVERLAP / 2;
        (start.max(0), end.min(length), name)
    };
    (0..count).map(stretch).collect()
}

fn crop(picture: &Picture, part: Area) -> Picture {
    let (width, height) = (part.width as usize, part.height as usize);
    let stride = picture.width * 4;
    let rows = picture.pixels.chunks_exact(stride);
    let start = part.left as usize * 4;
    Picture {
        width,
        height,
        pixels: rows
            .skip(part.top as usize)
            .take(height)
            .flat_map(|row| &row[start..start + width * 4])
            .copied()
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_small_monitors_whole() {
        let area = Area {
            left: 0,
            top: 0,
            width: 1280,
            height: 1024,
        };
        assert_eq!(parts(1280, 1024), [(area, String::new())]);
    }

    #[test]
    fn names_and_overlaps_the_parts() {
        let parts = parts(3440, 1440);
        let names: Vec<&str> = parts.iter().map(|(_, name)| name.as_str()).collect();
        assert_eq!(
            names,
            [
                "top left",
                "top middle",
                "top right",
                "bottom left",
                "bottom middle",
                "bottom right"
            ]
        );
        let middle = Area {
            left: 1096,
            top: 670,
            width: 1247,
            height: 770,
        };
        assert_eq!(parts[4].0, middle);
    }

    #[test]
    fn crops_the_right_pixels() {
        let picture = Picture {
            width: 4,
            height: 3,
            pixels: (0..12).flat_map(|pixel| [pixel; 4]).collect(),
        };
        let part = Area {
            left: 1,
            top: 1,
            width: 2,
            height: 2,
        };
        let cropped = crop(&picture, part);
        assert_eq!((cropped.width, cropped.height), (2, 2));
        assert_eq!(cropped.pixels, [5, 6, 9, 10].map(|p| [p; 4]).concat());
    }

    #[test]
    #[ignore = "takes pictures of the real screens"]
    fn takes_closeups_quickly() {
        let started = std::time::Instant::now();
        let shots = take().unwrap();
        println!("{} pieces in {:?}", shots.len(), started.elapsed());
        for shot in &shots {
            println!("{} {:?}, {} bytes", shot.screen, shot.area, shot.jpeg.len());
        }
        assert!(started.elapsed().as_millis() < 1500);
    }
}
