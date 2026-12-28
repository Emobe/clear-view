//! What `text_probe` judges its measurements with: no Windows calls, so it is unit-tested. The rules
//! of redrawn text themselves are cv-core's `text_walk`, `text_check` and `screen_text`.

use cv_core::ScreenRect;

/// Two texts more alike than this are not tried in each other's place.
pub const ALIKE_MAX: f32 = 0.6;

/// How alike two texts are, 0 to 1: the share of their characters that both have, in order.
pub fn alike(a: &str, b: &str) -> f32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.trim().chars().collect(), b.trim().chars().collect());
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let all = (a.len() + b.len()) as f32;
    // The longest run of characters in both, in order but with gaps: one row of the table at a time.
    let mut row = vec![0usize; b.len() + 1];
    for x in &a {
        let mut corner = 0;
        for (j, y) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = if x == y { corner + 1 } else { above.max(row[j]) };
            corner = above;
        }
    }
    2.0 * row[b.len()] as f32 / all
}

/// Whether a run may hold a password: it lies over a password field, or its text holds bullets or
/// the test page's secret. For the probe's own test of the walk's password rule.
pub fn leaks(text: &str, rect: &ScreenRect, fields: &[ScreenRect], secret: &str) -> bool {
    // Text right beside a field may touch its edge by the rounding.
    let inner = |f: &ScreenRect| {
        (f.width > 4 && f.height > 4)
            .then(|| ScreenRect { left: f.left + 2, top: f.top + 2, width: f.width - 4, height: f.height - 4 })
    };
    fields.iter().filter_map(inner).any(|f| rect.intersects(&f))
        || text.contains(['\u{2022}', '\u{25CF}', '\u{2219}', '\u{25AA}'])
        || (!secret.is_empty() && text.contains(secret))
}

/// The middle value; the higher of the two for an even count. `None` for no values.
pub fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(sorted.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, width: u32, height: u32) -> ScreenRect {
        ScreenRect { left, top, width, height }
    }

    #[test]
    fn alike_texts_are_left_out() {
        assert_eq!(alike("Sign in", " Sign in "), 1.0);
        assert_eq!(alike("abc", "xyz"), 0.0);
        assert_eq!(alike("", "abc"), 0.0);
        assert!(alike("3 hours ago", "5 hours ago") > ALIKE_MAX);
        assert!(alike("Accept all cookies", "Top stories") < ALIKE_MAX);
        assert_eq!(alike("abcd", "bd"), 2.0 * 2.0 / 6.0);
    }

    #[test]
    fn leaks_are_seen_by_place_bullets_and_secret() {
        let fields = [rect(100, 100, 80, 24)];
        assert!(leaks("anything", &rect(120, 104, 20, 16), &fields, "s3cret"));
        assert!(leaks("\u{2022}\u{2022}", &rect(0, 0, 20, 16), &fields, "s3cret"));
        assert!(leaks("my s3cret here", &rect(0, 0, 20, 16), &[], "s3cret"));
        // Beside it, one pixel over its edge.
        assert!(!leaks("Password", &rect(41, 104, 60, 16), &fields, "s3cret"));
        assert!(!leaks("Password", &rect(0, 0, 20, 16), &fields, ""));
    }

    #[test]
    fn median_takes_the_middle() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0]), Some(4.0));
        assert_eq!(median(&[]), None);
    }
}
