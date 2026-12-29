#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveKind {
    Linear,
    Bezier,
    PerfectCircle,
    CatmullRom,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SliderPath {
    pub kind: CurveKind,
    pub control_points: Vec<[f32; 2]>,
    points: Vec<[f32; 2]>,
    cumulative_lengths: Vec<f32>,
    pub pixel_length: f32,
}

impl SliderPath {
    pub fn new(kind: CurveKind, control_points: Vec<[f32; 2]>, pixel_length: f32) -> Self {
        let mut points = approximate(kind, &control_points);
        if points.is_empty() {
            points.push([0.0, 0.0]);
        }
        if points.len() == 1 {
            points.push(points[0]);
        }
        extend_to_length(&mut points, pixel_length);
        let cumulative_lengths = cumulative_lengths(&points);
        let calculated = cumulative_lengths.last().copied().unwrap_or(0.0);
        Self {
            kind,
            control_points,
            points,
            cumulative_lengths,
            pixel_length: if pixel_length.is_finite() && pixel_length >= 0.0 {
                pixel_length.min(calculated)
            } else {
                calculated
            },
        }
    }

    pub fn position_at(&self, distance: f32) -> [f32; 2] {
        let distance = distance.clamp(0.0, self.pixel_length);
        let index = self
            .cumulative_lengths
            .partition_point(|length| *length < distance)
            .saturating_sub(1)
            .min(self.points.len() - 2);
        let start = self.cumulative_lengths[index];
        let end = self.cumulative_lengths[index + 1];
        let amount = if end > start {
            (distance - start) / (end - start)
        } else {
            0.0
        };
        interpolate(self.points[index], self.points[index + 1], amount)
    }

    pub fn position_at_progress(&self, progress: f64) -> [f32; 2] {
        self.position_at(progress.clamp(0.0, 1.0) as f32 * self.pixel_length)
    }

    pub fn samples(&self) -> &[[f32; 2]] {
        let length = self
            .cumulative_lengths
            .partition_point(|length| *length <= self.pixel_length)
            .max(1);
        &self.points[..length.min(self.points.len())]
    }
}

fn approximate(kind: CurveKind, control_points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    if control_points.len() < 2 {
        return control_points.to_vec();
    }
    match kind {
        CurveKind::Linear => control_points.to_vec(),
        CurveKind::Bezier => bezier(control_points),
        CurveKind::PerfectCircle if control_points.len() == 3 => {
            circular_arc(control_points).unwrap_or_else(|| bezier(control_points))
        }
        CurveKind::PerfectCircle => bezier(control_points),
        CurveKind::CatmullRom => catmull_rom(control_points),
    }
}

fn bezier(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut output = Vec::new();
    let mut start = 0;
    for index in 1..points.len() {
        let split = index + 1 == points.len() || points[index] == points[index - 1];
        if !split {
            continue;
        }
        let end = if index + 1 == points.len() {
            index + 1
        } else {
            index
        };
        if end > start {
            let segment = &points[start..end];
            let steps = (segment.len() * 24).max(24);
            for step in 0..=steps {
                if !output.is_empty() && step == 0 {
                    continue;
                }
                output.push(de_casteljau(segment, step as f32 / steps as f32));
            }
        }
        start = index;
    }
    output
}

fn de_casteljau(points: &[[f32; 2]], t: f32) -> [f32; 2] {
    let mut points = points.to_vec();
    for level in (1..points.len()).rev() {
        for index in 0..level {
            points[index] = interpolate(points[index], points[index + 1], t);
        }
    }
    points[0]
}

fn circular_arc(points: &[[f32; 2]]) -> Option<Vec<[f32; 2]>> {
    let [a, b, c] = [points[0], points[1], points[2]];
    let determinant = 2.0 * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if determinant.abs() < 0.001 {
        return None;
    }
    let a_squared = a[0] * a[0] + a[1] * a[1];
    let b_squared = b[0] * b[0] + b[1] * b[1];
    let c_squared = c[0] * c[0] + c[1] * c[1];
    let centre = [
        (a_squared * (b[1] - c[1]) + b_squared * (c[1] - a[1]) + c_squared * (a[1] - b[1]))
            / determinant,
        (a_squared * (c[0] - b[0]) + b_squared * (a[0] - c[0]) + c_squared * (b[0] - a[0]))
            / determinant,
    ];
    let radius = distance(a, centre);
    if !radius.is_finite() || radius > 10_000.0 {
        return None;
    }
    let start = (a[1] - centre[1]).atan2(a[0] - centre[0]);
    let middle = (b[1] - centre[1]).atan2(b[0] - centre[0]);
    let end = (c[1] - centre[1]).atan2(c[0] - centre[0]);
    let tau = std::f32::consts::TAU;
    let ccw_end = normalize(end - start, tau);
    let ccw_mid = normalize(middle - start, tau);
    let sweep = if ccw_mid > 0.0 && ccw_mid < ccw_end {
        ccw_end
    } else {
        ccw_end - tau
    };
    let steps = ((radius * sweep.abs()) as usize).clamp(24, 4096);
    Some(
        (0..=steps)
            .map(|step| {
                let angle = start + sweep * step as f32 / steps as f32;
                [
                    centre[0] + angle.cos() * radius,
                    centre[1] + angle.sin() * radius,
                ]
            })
            .collect(),
    )
}

fn catmull_rom(points: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut output = vec![points[0]];
    for index in 0..points.len() - 1 {
        let p0 = points[index.saturating_sub(1)];
        let p1 = points[index];
        let p2 = points[index + 1];
        let p3 = points[(index + 2).min(points.len() - 1)];
        for step in 1..=32 {
            let t = step as f32 / 32.0;
            let t2 = t * t;
            let t3 = t2 * t;
            let mut point = [0.0; 2];
            for axis in 0..2 {
                point[axis] = 0.5
                    * ((2.0 * p1[axis])
                        + (-p0[axis] + p2[axis]) * t
                        + (2.0 * p0[axis] - 5.0 * p1[axis] + 4.0 * p2[axis] - p3[axis]) * t2
                        + (-p0[axis] + 3.0 * p1[axis] - 3.0 * p2[axis] + p3[axis]) * t3);
            }
            output.push(point);
        }
    }
    output
}

fn extend_to_length(points: &mut Vec<[f32; 2]>, target: f32) {
    if !target.is_finite() || target < 0.0 {
        return;
    }
    let lengths = cumulative_lengths(points);
    let mut current = lengths.last().copied().unwrap_or(0.0);
    if current >= target {
        let mut truncated = Vec::new();
        for index in 1..points.len() {
            truncated.push(points[index - 1]);
            if lengths[index] >= target {
                let start = lengths[index - 1];
                let amount = if lengths[index] > start {
                    (target - start) / (lengths[index] - start)
                } else {
                    0.0
                };
                truncated.push(interpolate(points[index - 1], points[index], amount));
                *points = truncated;
                return;
            }
        }
        return;
    }
    let direction = normalized(subtract(points[points.len() - 1], points[points.len() - 2]));
    while current < target {
        let next = (current + 4.0).min(target);
        let last = points[points.len() - 1];
        points.push(add(last, multiply(direction, next - current)));
        current = next;
    }
}

fn cumulative_lengths(points: &[[f32; 2]]) -> Vec<f32> {
    let mut lengths = Vec::with_capacity(points.len());
    lengths.push(0.0);
    for pair in points.windows(2) {
        lengths.push(lengths.last().copied().unwrap_or(0.0) + distance(pair[0], pair[1]));
    }
    lengths
}

fn normalize(value: f32, modulus: f32) -> f32 {
    value.rem_euclid(modulus)
}

fn interpolate(a: [f32; 2], b: [f32; 2], amount: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * amount, a[1] + (b[1] - a[1]) * amount]
}

fn subtract(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn add(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

fn multiply(point: [f32; 2], value: f32) -> [f32; 2] {
    [point[0] * value, point[1] * value]
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    subtract(a, b)
        .map(|value| value * value)
        .iter()
        .sum::<f32>()
        .sqrt()
}

fn normalized(point: [f32; 2]) -> [f32; 2] {
    let length = point.map(|value| value * value).iter().sum::<f32>().sqrt();
    if length > f32::EPSILON {
        [point[0] / length, point[1] / length]
    } else {
        [1.0, 0.0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linear_path_honours_requested_length_and_endpoints() {
        let path = SliderPath::new(CurveKind::Linear, vec![[0.0, 0.0], [100.0, 0.0]], 50.0);
        assert_eq!(path.pixel_length, 50.0);
        assert_eq!(path.position_at(25.0), [25.0, 0.0]);
        assert_eq!(path.position_at_progress(1.0), [50.0, 0.0]);
    }

    #[test]
    fn short_curve_is_extended_in_its_last_direction() {
        let path = SliderPath::new(CurveKind::Linear, vec![[0.0, 0.0], [10.0, 0.0]], 25.0);
        assert_eq!(path.position_at_progress(1.0), [25.0, 0.0]);
    }

    #[test]
    fn circle_path_interpolates_deterministically() {
        let path = SliderPath::new(
            CurveKind::PerfectCircle,
            vec![[1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]],
            std::f32::consts::PI,
        );
        let mid = path.position_at_progress(0.5);
        assert!(mid[0].abs() < 0.05 && (mid[1] - 1.0).abs() < 0.05);
        let end = path.position_at_progress(1.0);
        assert!((end[0] + 1.0).abs() < 0.01);
        assert!(end[1].abs() < 0.01);
    }

    #[test]
    fn circle_path_handles_reverse_orientation() {
        let path = SliderPath::new(
            CurveKind::PerfectCircle,
            vec![[1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]],
            std::f32::consts::PI,
        );
        let mid = path.position_at_progress(0.5);
        assert!(mid[0].abs() < 0.05 && (mid[1] + 1.0).abs() < 0.05);
        let end = path.position_at_progress(1.0);
        assert!((end[0] + 1.0).abs() < 0.01);
        assert!(end[1].abs() < 0.01);
    }
}
