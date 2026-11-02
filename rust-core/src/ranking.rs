//! Approximates HN's front-page order. Algolia only exposes the 30 stories
//! currently on the front page (`tags=front_page`) and can't sort by a custom
//! formula, so we fetch recent candidates and rank them here instead.

use crate::model::Story;

pub(crate) const PAGE_SIZE: usize = 20;
/// How deep the ranked list goes (15 pages). Past this the scores are noise.
pub(crate) const MAX_STORIES: usize = 300;
/// Stories older than this basically never sit on the front page.
pub(crate) const CANDIDATE_WINDOW_SECS: i64 = 48 * 3600;

pub(crate) struct Candidate {
    pub story: Story,
    pub created_at: i64,
}

/// HN's published gravity formula: `(points - 1) / (age_hours + 2)^1.8`.
/// It ignores HN's moderation penalties (flags, "controversial" demotion,
/// domain penalties), so the order is close to, not identical to, the real one.
fn score(points: i32, age_secs: i64) -> f64 {
    let age_hours = age_secs.max(0) as f64 / 3600.0;
    f64::from((points - 1).max(0)) / (age_hours + 2.0).powf(1.8)
}

pub(crate) fn rank(candidates: Vec<Candidate>, now: i64) -> Vec<Story> {
    let mut scored: Vec<(f64, Candidate)> = candidates
        .into_iter()
        .map(|c| (score(c.story.points, now - c.created_at), c))
        .collect();
    // Newer first on equal scores, so the order is deterministic.
    scored.sort_by(|(a, ca), (b, cb)| {
        b.total_cmp(a)
            .then_with(|| cb.created_at.cmp(&ca.created_at))
    });
    scored
        .into_iter()
        .take(MAX_STORIES)
        .map(|(_, c)| c.story)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000;
    const HOUR: i64 = 3600;

    fn candidate(id: &str, points: i32, age_hours: i64) -> Candidate {
        Candidate {
            story: Story {
                id: id.to_string(),
                title: id.to_string(),
                url: None,
                author: String::new(),
                points,
                num_comments: 0,
            },
            created_at: NOW - age_hours * HOUR,
        }
    }

    fn ids(stories: &[Story]) -> Vec<&str> {
        stories.iter().map(|s| s.id.as_str()).collect()
    }

    #[test]
    fn newer_story_outranks_older_one_with_the_same_points() {
        let ranked = rank(
            vec![candidate("old", 100, 20), candidate("new", 100, 2)],
            NOW,
        );
        assert_eq!(ids(&ranked), ["new", "old"]);
    }

    #[test]
    fn a_strong_older_story_can_still_beat_a_weak_new_one() {
        let ranked = rank(
            vec![candidate("weak", 5, 1), candidate("strong", 800, 10)],
            NOW,
        );
        assert_eq!(ids(&ranked), ["strong", "weak"]);
    }

    #[test]
    fn zero_point_and_future_dated_stories_do_not_panic_or_go_negative() {
        let ranked = rank(
            vec![candidate("zero", 0, 3), candidate("future", 10, -5)],
            NOW,
        );
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].id, "future");
    }

    #[test]
    fn caps_the_list_length() {
        let many = (0..MAX_STORIES + 50)
            .map(|i| candidate(&i.to_string(), 10, 1))
            .collect();
        assert_eq!(rank(many, NOW).len(), MAX_STORIES);
    }
}
