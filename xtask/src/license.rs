use std::collections::BTreeSet;

const MIT_TEXT: &str = include_str!("../licenses/MIT.txt");
const BSD_2_CLAUSE_TEXT: &str = include_str!("../licenses/BSD-2-Clause.txt");
const BSD_3_CLAUSE_TEXT: &str = include_str!("../licenses/BSD-3-Clause.txt");
const ISC_TEXT: &str = include_str!("../licenses/ISC.txt");
const APACHE_2_TEXT: &str = include_str!("../licenses/Apache-2.0.txt");
const GPL_3_TEXT: &str = include_str!("../licenses/GPL-3.0.txt");
const GPL_2_TEXT: &str = include_str!("../licenses/GPL-2.0.txt");
const AGPL_3_TEXT: &str = include_str!("../../LICENSE");
const UNLICENSE_TEXT: &str = include_str!("../licenses/Unlicense.txt");
const CC0_1_TEXT: &str = include_str!("../licenses/CC0-1.0.txt");
const ZERO_BSD_TEXT: &str = include_str!("../licenses/0BSD.txt");
const WTFPL_TEXT: &str = include_str!("../licenses/WTFPL.txt");
const ZLIB_TEXT: &str = include_str!("../licenses/Zlib.txt");
const MPL_2_TEXT: &str = include_str!("../licenses/MPL-2.0.txt");

/// Unambiguous AGPL-3.0-compatible licenses permitted for bundled third-party themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ApprovedLicense {
    Mit,
    Bsd2Clause,
    Bsd3Clause,
    Isc,
    Apache2,
    Gpl3Only,
    Gpl3OrLater,
    Gpl2OrLater,
    Agpl3Only,
    Agpl3OrLater,
    Unlicense,
    Cc0,
    ZeroBsd,
    Wtfpl,
    Zlib,
    Mpl2,
}

impl ApprovedLicense {
    /// Returns the canonical SPDX identifier for this license.
    #[must_use]
    pub const fn spdx_id(self) -> &'static str {
        match self {
            Self::Mit => "MIT",
            Self::Bsd2Clause => "BSD-2-Clause",
            Self::Bsd3Clause => "BSD-3-Clause",
            Self::Isc => "ISC",
            Self::Apache2 => "Apache-2.0",
            Self::Gpl3Only => "GPL-3.0-only",
            Self::Gpl3OrLater => "GPL-3.0-or-later",
            Self::Gpl2OrLater => "GPL-2.0-or-later",
            Self::Agpl3Only => "AGPL-3.0-only",
            Self::Agpl3OrLater => "AGPL-3.0-or-later",
            Self::Unlicense => "Unlicense",
            Self::Cc0 => "CC0-1.0",
            Self::ZeroBsd => "0BSD",
            Self::Wtfpl => "WTFPL",
            Self::Zlib => "Zlib",
            Self::Mpl2 => "MPL-2.0",
        }
    }

    /// Returns the canonical standard license text bundled for notice generation.
    #[must_use]
    pub const fn full_text(self) -> &'static str {
        match self {
            Self::Mit => MIT_TEXT,
            Self::Bsd2Clause => BSD_2_CLAUSE_TEXT,
            Self::Bsd3Clause => BSD_3_CLAUSE_TEXT,
            Self::Isc => ISC_TEXT,
            Self::Apache2 => APACHE_2_TEXT,
            Self::Gpl3Only | Self::Gpl3OrLater => GPL_3_TEXT,
            Self::Gpl2OrLater => GPL_2_TEXT,
            Self::Agpl3Only | Self::Agpl3OrLater => AGPL_3_TEXT,
            Self::Unlicense => UNLICENSE_TEXT,
            Self::Cc0 => CC0_1_TEXT,
            Self::ZeroBsd => ZERO_BSD_TEXT,
            Self::Wtfpl => WTFPL_TEXT,
            Self::Zlib => ZLIB_TEXT,
            Self::Mpl2 => MPL_2_TEXT,
        }
    }

    /// Deduplication key for shared base license texts (e.g. `GPL-3.0-only` and `GPL-3.0-or-later`).
    #[must_use]
    pub const fn text_group_title(self) -> &'static str {
        match self {
            Self::Gpl3Only | Self::Gpl3OrLater => "GNU General Public License v3.0 (GPL-3.0)",
            Self::Gpl2OrLater => "GNU General Public License v2.0 (GPL-2.0)",
            Self::Agpl3Only | Self::Agpl3OrLater => {
                "GNU Affero General Public License v3.0 (AGPL-3.0)"
            }
            _ => self.spdx_id(),
        }
    }
}

/// Outcome of evaluating an upstream theme's declared license against the strict AGPL-3.0 allowlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenseDecision {
    /// Theme carries an unambiguous, AGPL-3.0-compatible license.
    Approved(ApprovedLicense),
    /// Theme is excluded with a clear audit label (for example `<missing>` or `GPL-2.0`).
    Rejected(String),
}

/// Classifies a raw upstream license declaration strictly against the AGPL-3.0 compatibility allowlist.
#[must_use]
pub fn classify_license(raw: Option<&str>) -> LicenseDecision {
    let Some(trimmed) = raw.map(str::trim).filter(|value| !value.is_empty()) else {
        return LicenseDecision::Rejected(String::from("<missing>"));
    };

    let normalized = normalize_license_key(trimmed);
    match normalized.as_str() {
        "mit" | "mit license" | "the mit license" | "mit/x11" | "expat" => {
            LicenseDecision::Approved(ApprovedLicense::Mit)
        }
        "bsd-2-clause"
        | "bsd 2-clause"
        | "bsd 2 clause"
        | "bsd-2"
        | "2-clause bsd"
        | "the bsd 2-clause license" => LicenseDecision::Approved(ApprovedLicense::Bsd2Clause),
        "bsd-3-clause"
        | "bsd 3-clause"
        | "bsd 3 clause"
        | "bsd-3"
        | "3-clause bsd"
        | "the bsd 3-clause license" => LicenseDecision::Approved(ApprovedLicense::Bsd3Clause),
        "isc" | "isc license" => LicenseDecision::Approved(ApprovedLicense::Isc),
        "apache-2.0" | "apache 2.0" | "apache license 2.0" | "apache-2" => {
            LicenseDecision::Approved(ApprovedLicense::Apache2)
        }
        "gpl-3.0" | "gpl-3.0-only" | "gplv3" | "gpl v3" | "gpl 3.0" | "gnu gpl v3"
        | "gnu gplv3" => LicenseDecision::Approved(ApprovedLicense::Gpl3Only),
        "gpl-3.0-or-later" | "gpl-3.0+" | "gplv3+" => {
            LicenseDecision::Approved(ApprovedLicense::Gpl3OrLater)
        }
        "gpl-2.0-or-later" | "gpl-2.0+" | "gplv2+" => {
            LicenseDecision::Approved(ApprovedLicense::Gpl2OrLater)
        }
        "agpl-3.0" | "agpl-3.0-only" | "agplv3" => {
            LicenseDecision::Approved(ApprovedLicense::Agpl3Only)
        }
        "agpl-3.0-or-later" | "agpl-3.0+" | "agplv3+" => {
            LicenseDecision::Approved(ApprovedLicense::Agpl3OrLater)
        }
        "unlicense" | "the unlicense" => LicenseDecision::Approved(ApprovedLicense::Unlicense),
        "cc0-1.0" | "cc0 1.0" | "cc0" => LicenseDecision::Approved(ApprovedLicense::Cc0),
        "0bsd" | "bsd-0-clause" => LicenseDecision::Approved(ApprovedLicense::ZeroBsd),
        "wtfpl" => LicenseDecision::Approved(ApprovedLicense::Wtfpl),
        "zlib" => LicenseDecision::Approved(ApprovedLicense::Zlib),
        "mpl-2.0" | "mpl 2.0" => LicenseDecision::Approved(ApprovedLicense::Mpl2),
        _ => LicenseDecision::Rejected(trimmed.to_owned()),
    }
}

/// Named title and canonical license text pair for `THIRD_PARTY_THEMES.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LicenseTextBlock {
    /// Display heading for the license section.
    pub title: &'static str,
    /// Verbatim license text.
    pub text: &'static str,
}

/// Collects unique license text blocks in deterministic display order.
#[must_use]
pub fn unique_license_texts(
    licenses: impl IntoIterator<Item = ApprovedLicense>,
) -> Vec<LicenseTextBlock> {
    let sorted: BTreeSet<ApprovedLicense> = licenses.into_iter().collect();
    let mut seen_groups = BTreeSet::new();
    let mut texts = Vec::new();

    for license in sorted {
        let group = license.text_group_title();
        if seen_groups.insert(group) {
            texts.push(LicenseTextBlock {
                title: group,
                text: license.full_text(),
            });
        }
    }

    texts
}

fn normalize_license_key(raw: &str) -> String {
    raw.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_ascii_lowercase()
}
