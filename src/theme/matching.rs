use std::collections::BTreeMap;

/// Candidate identifiers and payload used when matching `--theme <NAME>` within a discovery tier.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatchCandidate<'a, T> {
    /// Human-readable display name of the theme.
    pub display_name: &'a str,
    /// Optional `.conf` filename stem (without extension).
    pub file_stem: Option<&'a str>,
    /// Tier-specific payload returned when this candidate matches.
    pub value: T,
}

/// Normalizes a theme name into a trimmed, lowercase lookup and deduplication key.
#[must_use]
pub fn normalize_theme_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Converts a theme name or filename stem into a lowercase hyphenated slug.
#[must_use]
pub fn slugify_theme_name(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut previous_was_separator = true;

    for ch in name.trim().chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                slug.push(lower);
            }
            previous_was_separator = false;
        } else if !previous_was_separator {
            slug.push('-');
            previous_was_separator = true;
        }
    }

    if slug.ends_with('-') {
        slug.pop();
    }

    slug
}

/// Resolves `query` against `candidates` within a single tier.
///
/// Matching order:
/// 1. Exact case-insensitive match on `display_name`
/// 2. Unique case-insensitive match on `file_stem`
/// 3. Unique normalized slug match on `display_name` or `file_stem`
///
/// # Errors
///
/// Returns an error if `query` matches multiple distinct themes in the fallback stages.
pub fn resolve_candidate_match<'a, T>(
    query: &str,
    candidates: &'a [MatchCandidate<'a, T>],
) -> anyhow::Result<Option<&'a T>> {
    let query_key = normalize_theme_key(query);
    if query_key.is_empty() {
        return Ok(None);
    }

    if let Some(matched) = candidates
        .iter()
        .find(|candidate| normalize_theme_key(candidate.display_name) == query_key)
    {
        return Ok(Some(&matched.value));
    }

    let stem_matches: Vec<&MatchCandidate<'a, T>> = candidates
        .iter()
        .filter(|candidate| {
            candidate
                .file_stem
                .is_some_and(|stem| normalize_theme_key(stem) == query_key)
        })
        .collect();
    if let Some(unique) = pick_unique_match(query, &stem_matches)? {
        return Ok(Some(unique));
    }

    let query_slug = slugify_theme_name(query);
    if query_slug.is_empty() {
        return Ok(None);
    }

    let slug_matches: Vec<&MatchCandidate<'a, T>> = candidates
        .iter()
        .filter(|candidate| {
            slugify_theme_name(candidate.display_name) == query_slug
                || candidate
                    .file_stem
                    .is_some_and(|stem| slugify_theme_name(stem) == query_slug)
        })
        .collect();

    pick_unique_match(query, &slug_matches)
}

fn pick_unique_match<'a, T>(
    query: &str,
    matches: &[&'a MatchCandidate<'a, T>],
) -> anyhow::Result<Option<&'a T>> {
    match matches {
        [] => Ok(None),
        [single] => Ok(Some(&single.value)),
        many => {
            let mut distinct_names: BTreeMap<String, &'a str> = BTreeMap::new();
            for candidate in many {
                let normalized = normalize_theme_key(candidate.display_name);
                distinct_names
                    .entry(normalized)
                    .or_insert(candidate.display_name);
            }

            if distinct_names.len() == 1 {
                return Ok(Some(&many[0].value));
            }

            let joined_names = distinct_names.into_values().collect::<Vec<_>>().join(", ");
            anyhow::bail!(
                "Theme name `{query}` is ambiguous and matches multiple themes: {joined_names}"
            )
        }
    }
}
