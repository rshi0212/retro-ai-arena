//! Optional position- and palette-independent matching for Beacon templates.
//! Compare connected changes, never arbitrary patches of the final image.
use super::{present, validate, Template, MIN_SUPPORT, PIXELS};
use std::collections::BTreeMap;

const WIDTH: usize = 256;

// Row-major offsets relative to a bounding box and local color classes.
type Pattern = Vec<(usize, u8)>;

pub struct Region {
    /// Left, top, width and height in the observed frame.
    pub bounds: [usize; 4],
    pub pixels: usize,
}

pub struct Regions {
    required: BTreeMap<Pattern, usize>,
    pub(super) pixels: usize,
}

// Iterative flood fill. A frame-sized component must not exhaust the stack.
fn components(mut mask: Vec<Option<u8>>, mut visit: impl FnMut(Pattern, Region)) {
    for start in 0..PIXELS {
        let Some(first) = mask[start].take() else {
            continue;
        };
        let mut points = vec![(start, first)];
        let (mut left, top) = (start % WIDTH, start / WIDTH);
        let (mut right, mut bottom) = (left, top);
        let mut next = 0;
        while next < points.len() {
            let i = points[next].0;
            next += 1;
            let x = i % WIDTH;
            left = left.min(x);
            right = right.max(x);
            bottom = bottom.max(i / WIDTH);
            let mut add = |j: usize| {
                if let Some(color) = mask[j].take() {
                    points.push((j, color));
                }
            };
            if x > 0 {
                add(i - 1);
            }
            if x + 1 < WIDTH {
                add(i + 1);
            }
            if i >= WIDTH {
                add(i - WIDTH);
            }
            if i + WIDTH < PIXELS {
                add(i + WIDTH);
            }
        }
        // Renumber colors by first occurrence. A recoloring may permute
        // classes, but may neither merge nor split them.
        points.sort_unstable();
        let mut labels = [0u8; 64];
        let mut count = 0;
        for (i, color) in &mut points {
            *i -= top * WIDTH + left;
            let label = &mut labels[*color as usize];
            if *label == 0 {
                count += 1;
                *label = count;
            }
            *color = *label;
        }
        let region = Region {
            bounds: [left, top, right - left + 1, bottom - top + 1],
            pixels: points.len(),
        };
        visit(points, region);
    }
}

impl Regions {
    pub(super) fn sizes(&self) -> Vec<usize> {
        self.required.keys().map(Vec::len).collect()
    }

    // Count every copy of each template shape, in canonical pattern order.
    // The caller validates frames and palette indices before either census.
    pub(super) fn census(&self, reference: &[u8], frames: &[&[u8]]) -> Vec<u16> {
        let mask = frames[0]
            .iter()
            .enumerate()
            .map(|(i, &color)| {
                (reference[i] != color && frames[1..].iter().all(|f| f[i] == color))
                    .then_some(color)
            })
            .collect();
        let mut counts = BTreeMap::new();
        components(mask, |pattern, _| {
            if self.required.contains_key(&pattern) {
                *counts.entry(pattern).or_insert(0u16) += 1;
            }
        });
        self.required
            .keys()
            .map(|p| counts.get(p).copied().unwrap_or(0))
            .collect()
    }

    /// Require two or more substantial changes, including a color pattern.
    /// Never silently discard a weak part of the training evidence.
    pub fn new(goal: &Template) -> Result<Self, String> {
        let mut mask = vec![None; PIXELS];
        for &(i, color) in goal.points() {
            mask[i] = Some(color);
        }
        let mut required = BTreeMap::new();
        components(mask, |pattern, _| {
            *required.entry(pattern).or_default() += 1
        });
        if required.values().sum::<usize>() < 2
            || required.keys().any(|p| p.len() < MIN_SUPPORT)
            || !required.keys().flatten().any(|&(_, label)| label > 1)
        {
            return Err("need multiple Beacon regions of 8+ pixels and color contrast".into());
        }
        Ok(Self {
            required,
            pixels: goal.points().len(),
        })
    }

    /// One observed component can satisfy at most one required occurrence.
    /// A full match accounts for exactly as many pixels as the source template.
    pub fn locate(&self, frames: &[&[u8]]) -> Result<Vec<Region>, String> {
        self.locate_changes(frames, false)
    }

    // Relaxed matches must include a selected component whose final colors
    // are all new. A nearby strict match can merge with a returning pixel
    // and disappear from the final set of shapes.
    pub(super) fn locate_changes(
        &self,
        frames: &[&[u8]],
        allow_returns: bool,
    ) -> Result<Vec<Region>, String> {
        let end = validate(frames)?;
        if frames.iter().any(|f| f.iter().any(|&v| v >= 64)) {
            return Err("invalid Beacon palette index".into());
        }
        if end == 0 {
            return Ok(vec![]); // No preceding observation to establish a change.
        }
        let start = if allow_returns { end - 1 } else { 0 };
        let mask = frames[end]
            .iter()
            .enumerate()
            .map(|(i, &color)| present(&frames[start..], end - start, (i, color)).then_some(color))
            .collect();
        let mut remaining = self.required.clone();
        let mut found = vec![];
        let mut anchored = !allow_returns;
        components(mask, |pattern, region| {
            if let Some(n) = remaining.get_mut(&pattern) {
                if *n > 0 {
                    *n -= 1;
                    let origin = region.bounds[1] * WIDTH + region.bounds[0];
                    anchored = anchored
                        || pattern.iter().all(|&(offset, _)| {
                            let i = origin + offset;
                            present(frames, end, (i, frames[end][i]))
                        });
                    found.push(region);
                }
            }
        });
        Ok(if anchored { found } else { vec![] })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bars(starts: &[usize]) -> Template {
        let points = starts
            .iter()
            .flat_map(|start| (0..8).map(move |x| (start + x, 1 + (x % 2) as u8)))
            .collect();
        Template::new(2, points).unwrap()
    }

    #[test]
    fn translated_duplicates_need_distinct_evidence_even_across_row_edges() {
        // Last eight pixels of one line, first eight of the next.
        let template = bars(&[248, 256]);
        let matcher = Regions::new(&template).unwrap();
        let blank = vec![0; PIXELS];
        let mut image = blank.clone();
        let pattern = [63, 2, 63, 2, 63, 2, 63, 2];
        image[0..8].copy_from_slice(&pattern);
        let detect = |f: &[u8]| matcher.locate(&[&blank, f, f, f]).unwrap();
        assert_eq!(detect(&image).len(), 1);
        image[PIXELS - 8..].copy_from_slice(&[3, 1, 3, 1, 3, 1, 3, 1]);
        let found = detect(&image);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].bounds, [0, 0, 8, 1]);
        assert_eq!(found[1].bounds, [248, 239, 8, 1]);
        assert_eq!(template.support(&[&blank, &image, &image, &image]), Ok(0));
        image[64..72].copy_from_slice(&pattern);
        assert_eq!(detect(&image).len(), 2);
    }

    #[test]
    fn changes_must_preserve_shape_color_classes_and_timing() {
        let matcher = Regions::new(&bars(&[0, 32])).unwrap();
        let blank = vec![0; PIXELS];
        let mut image = blank.clone();
        image[42..50].copy_from_slice(&[4, 5, 4, 5, 4, 5, 4, 5]);
        let score = |frames: &[&[u8]]| matcher.locate(frames).unwrap().len();
        assert_eq!(score(&[&image, &image, &image]), 0);
        assert_eq!(score(&[&blank, &image, &image, &image]), 1);
        assert_eq!(score(&[&image, &blank, &image, &image, &image]), 0);
        assert_eq!(score(&[&blank, &image, &blank, &image]), 0);
        for (i, color) in [(42, 0), (43, 4), (44, 9), (50, 4)] {
            let mut changed = image.clone();
            changed[i] = color;
            assert_eq!(score(&[&blank, &changed, &changed, &changed]), 0);
        }
        image[0] = 64;
        assert!(matcher.locate(&[&blank, &image, &image, &image]).is_err());
        assert!(matcher.locate(&[&image, &image, &[1]]).is_err());
    }

    #[test]
    fn weak_templates_are_never_partially_used() {
        assert!(Regions::new(&bars(&[0])).is_err());
        let mono = Template::new(2, (0..16).map(|x| (x + x / 8, 1)).collect()).unwrap();
        assert!(Regions::new(&mono).is_err());
        let mut points = bars(&[0, 32]).points().to_vec();
        points.push((512, 3));
        assert!(Regions::new(&Template::new(2, points).unwrap()).is_err());
    }
}
