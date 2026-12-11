//! Consent per provider and model, and adapters turned off by the runtime guard. Both live in
//! `prefs.json`; neither holds any text.

use super::{Kind, Provider, local, opencode};
use rune_core::prefs::Prefs;
use std::collections::BTreeMap;

const CONSENT: &str = "consent";
const DISABLED: &str = "adapter_disabled";
const VERDICTS: &str = "cli_verdicts";

/// The first-use check of a CLI version that is not in the adapter's `VERIFIED` list (ADR 0012).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// The user agreed to the check; the next rewrite runs it.
    Allowed,
    Passed,
    /// The top-level entry the CLI made in its private config folder, such as `sessions`.
    Failed(String),
    /// Failed, then the user read that this version saves files that can hold the text and chose
    /// to use it anyway (ADR 0013). Keeps the entry the check found, for Settings.
    Accepted(String),
}

/// Saved per version, with the adapter revision that ran it: new flags need a new check.
#[derive(serde::Serialize, serde::Deserialize)]
struct Saved {
    verdict: Verdict,
    adapter: u32,
}

type AllVerdicts = BTreeMap<String, BTreeMap<String, Saved>>;

/// A server outside this Mac gets its own key with its host, so moving the same model to
/// another machine asks again. Loopback keeps the plain key it always had.
fn consent_key(provider: &Provider) -> String {
    match provider {
        Provider::Local { endpoint, model } if let Some(host) = local::network_host(endpoint) => {
            format!("local@{host}:{model}")
        }
        _ => format!("{}:{}", provider.kind().key(), provider.model()),
    }
}

pub fn has_consent(prefs: &Prefs, provider: &Provider) -> bool {
    let map: BTreeMap<String, bool> = prefs.get(CONSENT).unwrap_or_default();
    map.get(&consent_key(provider)).copied().unwrap_or(false)
}

pub fn grant(prefs: &mut Prefs, provider: &Provider) -> Result<(), String> {
    let mut map: BTreeMap<String, bool> = prefs.get(CONSENT).unwrap_or_default();
    map.insert(consent_key(provider), true);
    prefs.set(CONSENT, &map).map_err(|e| e.to_string())
}

/// Settings → Privacy: revoking all asks again before the next request.
pub fn revoke_all(prefs: &mut Prefs) -> Result<(), String> {
    prefs.remove(CONSENT).map_err(|e| e.to_string())
}

/// The consent question shown before the first request with this provider and model.
pub fn question(provider: &Provider) -> String {
    if let Provider::Local { endpoint, model } = provider
        && let Some(host) = local::network_host(endpoint)
    {
        let mut text = t!("consent.network", provider = Kind::Local.name(), host = host, model = model);
        if endpoint.starts_with("http://") {
            text.push(' ');
            text.push_str(t!("consent.plain_http"));
        }
        return text;
    }
    let mut text = t!("consent.question", provider = provider.kind().name(), model = provider.model());
    if provider.kind() == Kind::OpenCode && opencode::is_free_model(provider.model()) {
        text.push(' ');
        text.push_str(t!("consent.free_model"));
    }
    text
}

pub fn disabled_reason(prefs: &Prefs, kind: Kind) -> Option<String> {
    let map: BTreeMap<String, String> = prefs.get(DISABLED).unwrap_or_default();
    map.get(kind.key()).cloned()
}

/// Called when the runtime guard saw the CLI write files. Nothing is deleted.
pub fn disable(prefs: &mut Prefs, kind: Kind, folder: &str) -> Result<String, String> {
    let reason = t!("consent.disabled", provider = kind.name(), folder = folder);
    let mut map: BTreeMap<String, String> = prefs.get(DISABLED).unwrap_or_default();
    map.insert(kind.key().into(), reason.clone());
    prefs.set(DISABLED, &map).map_err(|e| e.to_string())?;
    Ok(reason)
}

/// Settings: the user turns the adapter on again after reading the warning.
pub fn enable(prefs: &mut Prefs, kind: Kind) -> Result<(), String> {
    let mut map: BTreeMap<String, String> = prefs.get(DISABLED).unwrap_or_default();
    map.remove(kind.key());
    prefs.set(DISABLED, &map).map_err(|e| e.to_string())
}

/// The verdicts for `kind` by version, only those from adapter revision `adapter`.
pub fn verdicts(prefs: &Prefs, kind: Kind, adapter: u32) -> BTreeMap<String, Verdict> {
    let all: AllVerdicts = prefs.get(VERDICTS).unwrap_or_default();
    let saved = all.get(kind.key()).into_iter().flatten();
    saved.filter(|(_, saved)| saved.adapter == adapter).map(|(v, saved)| (v.clone(), saved.verdict.clone())).collect()
}

pub fn set_verdict(prefs: &mut Prefs, kind: Kind, version: &str, adapter: u32, verdict: Verdict) -> Result<(), String> {
    let mut all: AllVerdicts = prefs.get(VERDICTS).unwrap_or_default();
    all.entry(kind.key().into()).or_default().insert(version.into(), Saved { verdict, adapter });
    prefs.set(VERDICTS, &all).map_err(|e| e.to_string())
}

/// Settings → Check again: every version of `kind` asks for the check again.
pub fn clear_verdicts(prefs: &mut Prefs, kind: Kind) -> Result<(), String> {
    let mut all: AllVerdicts = prefs.get(VERDICTS).unwrap_or_default();
    all.remove(kind.key());
    prefs.set(VERDICTS, &all).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_is_per_provider_and_exact_model() {
        let mut prefs = Prefs::memory();
        let pi = Provider::Pi { model: "ollama/qwen2.5:0.5b".into() };
        assert!(!has_consent(&prefs, &pi));
        grant(&mut prefs, &pi).expect("grant");
        assert!(has_consent(&prefs, &pi));
        assert!(!has_consent(&prefs, &Provider::Pi { model: "ollama/qwen2.5:7b".into() }), "a new model asks again");
        assert!(!has_consent(&prefs, &Provider::OpenCode { model: "ollama/qwen2.5:0.5b".into() }));
        revoke_all(&mut prefs).expect("revoke");
        assert!(!has_consent(&prefs, &pi));
    }

    #[test]
    fn a_server_outside_this_mac_asks_again_and_names_its_host() {
        let mut prefs = Prefs::memory();
        let here = Provider::Local { endpoint: crate::provider::local::OLLAMA.into(), model: "qwen".into() };
        let lan = Provider::Local { endpoint: "http://192.168.1.5:11434/v1".into(), model: "qwen".into() };
        let tailnet = Provider::Local { endpoint: "https://box.tailnet.ts.net/v1".into(), model: "qwen".into() };
        grant(&mut prefs, &here).expect("grant");
        assert!(!has_consent(&prefs, &lan), "the same model on another machine asks again");
        grant(&mut prefs, &lan).expect("grant");
        assert!(!has_consent(&prefs, &tailnet));
        assert!(question(&lan).contains("on 192.168.1.5:11434 / qwen"));
        assert!(question(&lan).contains("Plain http is not encrypted"));
        assert!(!question(&tailnet).contains("Plain http"), "https needs no warning");
        assert_eq!(question(&here), "Send the selected text to Local AI / qwen?");
    }

    #[test]
    fn free_opencode_models_carry_the_privacy_note() {
        let free = Provider::OpenCode { model: "opencode/beam-free".into() };
        assert!(question(&free).ends_with("Free models can have different privacy terms and limits."));
        assert_eq!(
            question(&Provider::Local { endpoint: "x".into(), model: "qwen".into() }),
            "Send the selected text to Local AI / qwen?"
        );
    }

    #[test]
    fn a_disabled_adapter_stays_off_until_enabled() {
        let mut prefs = Prefs::memory();
        disable(&mut prefs, Kind::OpenCode, "~/.local/share/opencode").expect("disable");
        assert!(disabled_reason(&prefs, Kind::OpenCode).is_some_and(|r| r.contains("Nothing was deleted")));
        assert_eq!(disabled_reason(&prefs, Kind::Pi), None);
        enable(&mut prefs, Kind::OpenCode).expect("enable");
        assert_eq!(disabled_reason(&prefs, Kind::OpenCode), None);
    }
}
