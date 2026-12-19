//! Local classification and source metadata. Never persist full source URLs.
use crate::history::{Clip, Settings, normalize};
use regex::Regex;
use std::sync::LazyLock;
use url::Url;

#[derive(Default, Debug, PartialEq, Clone)]
pub struct Source {
    pub app: String,
    pub bundle: String,
    pub site: Option<String>,
    pub estimated: bool,
}

impl Source {
    pub fn excluded(&self, settings: &Settings) -> bool {
        settings.excluded_apps.iter().any(|rule| {
            let rule = normalize(rule.trim());
            let name = rule.strip_suffix(".app").unwrap_or(&rule);
            !name.is_empty() && (normalize(&self.app) == name || normalize(&self.bundle) == rule)
        })
    }

    pub fn label(&self) -> String {
        let app = if self.app.is_empty() {
            &self.bundle
        } else {
            &self.app
        };
        let mut label = if self.estimated && !app.is_empty() {
            format!("≈ {app}")
        } else {
            app.clone()
        };
        if let Some(site) = &self.site {
            if !label.is_empty() {
                label.push_str(" · ");
            }
            label.push_str(site);
        }
        if label.is_empty() {
            return "Source inconnue".into();
        }
        label
    }
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn domain(raw: &str) -> Option<String> {
    if raw.len() > 8192 {
        return None;
    }
    let url = Url::parse(raw.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    Some(url.host_str()?.to_owned())
}

#[derive(Debug, PartialEq)]
pub struct Capture {
    pub clip: Clip,
    pub source: Source,
    pub marked: bool,
}

impl From<Clip> for Capture {
    fn from(clip: Clip) -> Self {
        Self {
            clip,
            source: Source::default(),
            marked: false,
        }
    }
}

// Order matters: a specific type wins over a general password heuristic.
const FORMATS: &[(&str, &str)] = &[
    ("Clé privée", r"-----BEGIN (?:[A-Z0-9 ]+ )?PRIVATE KEY-----"),
    (
        "Mot de passe JKS",
        concat!(
            r"(?i)(?:\b(?:storepass(?:word)?|keypass(?:word)?|keystore[._-]?password|",
            r"jks[._-]?(?:password|pass))\b[\x22']?\s*(?:[:=]|\s)\s*\S|\bjks\s*[:=]\s*\S)"
        ),
    ),
    (
        "Jeton JWT",
        r"\beyJ[A-Za-z0-9_-]{6,}\.[A-Za-z0-9_-]{6,}\.[A-Za-z0-9_-]+",
    ),
    (
        "Jeton GitHub",
        r"\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})",
    ),
    (
        "Clé API",
        concat!(
            r"\b(?:sk-(?:proj-)?[A-Za-z0-9_-]{16,}|(?:sk|rk)_(?:live|test)_[a-zA-Z0-9]{12,}|",
            r"AIza[A-Za-z0-9_-]{32,}|(?:AKIA|ASIA)[A-Z0-9]{16})"
        ),
    ),
    (
        "Jeton d’accès",
        r"(?i)\b(?:bearer\s+\S{6,}|xox[baprs]-[a-z0-9-]{10,}|otpauth://\S+)",
    ),
    (
        "Mot de passe",
        concat!(
            r"(?i)(?:\b(?:pass(?:word|wd)?|pwd|mot de passe|mdp)\b|[._-](?:password|passwd|pwd)\b)",
            r"[\x22']?\s*[:=]\s*\S|[a-z]+://[^\s/@:]+:[^\s/@]+@"
        ),
    ),
    (
        "Secret ou clé API",
        concat!(
            r"(?i)(?:\b|_)(?:api[._-]?key|token|secret|access[._-]?token|client[._-]?secret)",
            r"\b[\x22']?\s*[:=]\s*\S"
        ),
    ),
    ("Code temporaire probable", r"^[0-9]{6,8}$"),
    (
        "Mot de passe probable",
        r"(?i)^(?:password|azerty|qwerty|motdepasse|changeit|adminadmin|letmein)(?:[0-9!]+)?$",
    ),
];

static PATTERNS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    FORMATS
        .iter()
        .map(|&(name, pattern)| (name, Regex::new(pattern).unwrap()))
        .collect()
});

pub fn classify(text: &str, marked: bool, settings: &Settings) -> Option<&'static str> {
    if settings.recognize_secrets {
        let t = text.trim();
        if let Some((kind, _)) = PATTERNS.iter().find(|(_, re)| re.is_match(t)) {
            return Some(*kind);
        }
        if probable(t) {
            return Some("Mot de passe probable");
        }
    }
    (settings.detect_markers && marked).then_some("Mot de passe signalé")
}

fn probable(t: &str) -> bool {
    if !(8..=256).contains(&t.len())
        || t.contains("://")
        || t.starts_with('/')
        || t.chars().any(char::is_whitespace)
    {
        return false;
    }
    let lower = t.chars().any(char::is_lowercase);
    let upper = t.chars().any(char::is_uppercase);
    let digit = t.chars().any(|c| c.is_ascii_digit());
    let symbol = t.chars().any(|c| !c.is_alphanumeric());
    let groups = [lower, upper, digit, symbol]
        .into_iter()
        .filter(|x| *x)
        .count();
    (groups >= 3 && (digit || t.len() >= 12))
        || (t.len() >= 20 && digit && (lower || upper) && !symbol)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinguishes_formats_and_ordinary_text() {
        let s = Settings::default();
        for (text, label) in [
            ("storePassword = exemple", "Mot de passe JKS"),
            ("keytool -storepass fictif", "Mot de passe JKS"),
            ("eyJabcdef.a1b2c3d4.fake", "Jeton JWT"),
            ("-----BEGIN OPENSSH PRIVATE KEY-----", "Clé privée"),
            ("G7*mock!Pass", "Mot de passe probable"),
            ("Azerty123", "Mot de passe probable"),
            ("123456", "Code temporaire probable"),
            ("password: exemple", "Mot de passe"),
            ("api_key=exemple", "Secret ou clé API"),
        ] {
            assert_eq!(classify(text, false, &s), Some(label));
        }
        for t in [
            "hello world",
            "2026",
            "https://example.test/Docs1",
            "fichier.jks",
        ] {
            assert_eq!(classify(t, false, &s), None);
        }
        assert!(classify("simple", true, &s).is_some());
        assert_eq!(
            classify(
                "simple",
                true,
                &Settings {
                    detect_markers: false,
                    ..s.clone()
                }
            ),
            None
        );
        assert_eq!(
            classify(
                "G7*mock!Pass",
                false,
                &Settings {
                    recognize_secrets: false,
                    ..s
                }
            ),
            None
        );
    }
    #[test]
    fn only_a_host_and_exact_app_names() {
        assert_eq!(
            domain("https://foo:bar@demo.test:8443/path?token=x#s").as_deref(),
            Some("demo.test")
        );
        assert!(domain("file:///private/doc").is_none());
        let a = Source {
            app: "Éditeur".into(),
            bundle: "com.example.edit".into(),
            ..Default::default()
        };
        let mut s = Settings::default();
        for rule in ["editeur.app", "COM.example.EDIT"] {
            s.excluded_apps = vec![rule.into()];
            assert!(a.excluded(&s));
        }
        s.excluded_apps = vec!["Edit".into()];
        assert!(!a.excluded(&s));
    }
}
