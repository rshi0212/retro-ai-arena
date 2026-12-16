//! Beacon learns a stable end-of-route image change across examples.
//! Training examples are selected by graph structure, never judge feedback.
//! A match is a hypothesis. A visually identical loss remains ambiguous.
pub mod context;
pub mod fusion;
pub mod regions;

pub const PIXELS: usize = 256 * 240;
pub const HOLD: usize = 2;
pub const MAX_EXAMPLES: usize = 64;
const MIN_SUPPORT: usize = 8;
pub type Points = Vec<(usize, u8)>;

#[derive(Default)]
pub struct Learner {
    count: usize,
    common: Points,
}

pub struct Template {
    count: usize,
    points: Points,
}

// Each observation is the route followed by two released frames. Require
// the final color for the entire hold and reject any earlier occurrence.
fn validate(frames: &[&[u8]]) -> Result<usize, String> {
    if frames.len() <= HOLD || frames.iter().any(|f| f.len() != PIXELS) {
        return Err("invalid Beacon observation".into());
    }
    Ok(frames.len() - HOLD - 1)
}

fn present(frames: &[&[u8]], end: usize, (i, color): (usize, u8)) -> bool {
    frames[end..].iter().all(|f| f[i] == color) && frames[..end].iter().all(|f| f[i] != color)
}

impl Learner {
    pub fn add(&mut self, frames: &[&[u8]]) -> Result<(), String> {
        let end = validate(frames)?;
        if end == 0 || self.count == MAX_EXAMPLES {
            return Err("need a preceding frame and at most 64 examples".into());
        }
        if self.count == 0 {
            self.common = frames[end].iter().copied().enumerate().collect();
        }
        self.common.retain(|&p| present(frames, end, p));
        self.count += 1;
        Ok(())
    }

    pub fn finish(self) -> Result<Template, String> {
        Template::new(self.count, self.common)
    }
}

impl Template {
    pub fn new(count: usize, points: Points) -> Result<Self, String> {
        if !(2..=MAX_EXAMPLES).contains(&count)
            || !(MIN_SUPPORT..=PIXELS).contains(&points.len())
            || points.windows(2).any(|w| w[0].0 >= w[1].0)
            || points.iter().any(|&(i, color)| i >= PIXELS || color >= 64)
        {
            return Err("invalid or insufficient Beacon evidence".into());
        }
        Ok(Self { count, points })
    }

    pub fn examples(&self) -> usize {
        self.count
    }

    pub fn points(&self) -> &[(usize, u8)] {
        &self.points
    }

    /// Report support for diagnostics. Stopping requires every point.
    pub fn support(&self, frames: &[&[u8]]) -> Result<usize, String> {
        let end = validate(frames)?;
        Ok(self
            .points
            .iter()
            .filter(|&&p| present(frames, end, p))
            .count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intersection_ignores_blink_and_requires_new_stable_colors() {
        let blank = vec![0; PIXELS];
        let mut end = blank.clone();
        end[10..20].fill(4);
        let mut blink = end.clone();
        blink[10] = 2;
        let mut before = blank.clone();
        before[19] = 4;
        let mut learner = Learner::default();
        learner.add(&[&blank, &end, &blink, &end]).unwrap();
        learner.add(&[&before, &end, &end, &end]).unwrap();
        let goal = learner.finish().unwrap();
        assert_eq!(goal.points().len(), 8);
        assert_eq!(goal.support(&[&blank, &end, &end, &end]), Ok(8));
        assert_eq!(goal.support(&[&end, &end, &end, &end]), Ok(0));
        assert_eq!(goal.support(&[&blank, &end, &blank, &end]), Ok(0));
        blink[14] = 3;
        assert_eq!(goal.support(&[&blank, &end, &end, &blink]), Ok(7));
        assert!(goal.support(&[&end, &end]).is_err());
        assert!(goal.support(&[&end, &end, &[0]]).is_err());
    }

    #[test]
    fn reject_weak_or_malformed_templates() {
        let mut points: Points = (0..8).map(|i| (i, 2)).collect();
        assert!(Template::new(1, points.clone()).is_err());
        assert!(Template::new(65, points.clone()).is_err());
        assert!(Template::new(2, points[..7].to_vec()).is_err());
        points[7] = (PIXELS, 1);
        assert!(Template::new(2, points.clone()).is_err());
        points[7] = (7, 64);
        assert!(Template::new(2, points.clone()).is_err());
        points[7] = points[6];
        assert!(Template::new(2, points).is_err());
        let image = vec![1; PIXELS];
        let mut trainer = Learner::default();
        assert!(trainer.add(&[&image, &image, &image]).is_err());
        for _ in 0..2 {
            trainer.add(&[&image, &image, &image, &image]).unwrap();
        }
        assert!(trainer.finish().is_err());
    }
}
