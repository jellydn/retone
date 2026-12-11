//! The Settings window: a sidebar of pages (General, Provider, Styles, Privacy), each a card of
//! rows, with the version and updates in the sidebar footer.
//!
//! Every change is validated before it is saved: a hotkey only after it registers, a provider
//! only when its endpoint is allowed (this Mac, or a private network after the opt-in) and its
//! model ID exact.

mod icons;
mod rows;
pub mod view;

use crate::config::Config;
use crate::i18n::Key;
use crate::popup::Popup;
use crate::provider::{Kind, consent, local};
use crate::shared::Shared;
use crate::styles::PRESETS;
use crate::updates::UpdateChannel;
use rune::{AppHandle, Latest, Shortcut, ShortcutError, ShortcutId, TextEdit, Tx};
use rune_kit::ShortcutRecorderState;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    General,
    Provider,
    Styles,
    Privacy,
}

pub const PAGES: [(Page, Key); 4] = [
    (Page::General, key!("settings.page.general")),
    (Page::Provider, key!("settings.page.provider")),
    (Page::Styles, key!("settings.page.styles")),
    (Page::Privacy, key!("settings.page.privacy")),
];

/// A page under a row with ›: only fields too long for a row get one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubPage {
    Address,
    CustomStyle,
    Recommended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HotkeyTest {
    #[default]
    Idle,
    Waiting,
    Passed,
}

/// One optional shortcut per style: the presets, then Custom.
pub const STYLE_SLOTS: usize = PRESETS.len() + 1;

/// Which shortcut a recorder sets: the main one, or the one for the style at this index.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    Main,
    Style(usize),
}

/// Popup keys a global shortcut must not take, or the popup could not use them.
const POPUP_CHORDS: [&str; 3] = ["super+c", "super+r", "super+p"];

pub struct SettingsUi {
    pub page: Page,
    pub sub_page: Option<SubPage>,
    /// The "Advanced" fold under the page's card.
    pub advanced_open: bool,
    /// The key of the dropdown whose list is open, if any.
    pub open_select: Option<&'static str>,
    /// What macOS says, read when the window opens; Retone does not keep its own copy.
    pub launch_at_login: bool,
    pub login_error: Option<String>,
    pub config: Config,
    pub recorder: ShortcutRecorderState,
    pub style_recorders: Vec<ShortcutRecorderState>,
    pub hotkey_test: HotkeyTest,
    /// Who holds the chord the last conflict refused, when Rune can tell.
    pub conflict_owner: Option<String>,
    pub endpoint: TextEdit,
    /// The "Allow LAN and Tailscale servers" switch; saved with the rest of the Provider page.
    pub allow_network: bool,
    /// A new API key typed in; Save moves it to the Keychain and clears the field.
    pub api_key: TextEdit,
    /// Whether a key is in the Keychain, from prefs, so the Keychain is not read here.
    pub api_key_saved: bool,
    pub local_model: TextEdit,
    pub pi_model: TextEdit,
    pub opencode_model: TextEdit,
    pub claude_model: TextEdit,
    pub codex_model: TextEdit,
    /// The optional program path of the chosen CLI provider; it follows the provider picker.
    pub cli_program: TextEdit,
    pub custom_style: TextEdit,
    pub provider_choice: Option<Kind>,
    pub update_channel: UpdateChannel,
    /// The last Save result on the Provider page.
    pub provider_status: Option<Result<String, String>>,
    pub models: Latest<Result<Vec<String>, String>>,
    pub listed_models: Option<Result<Vec<String>, String>>,
    /// The models the chosen CLI provider lists, for picking instead of typing an ID.
    pub cli_models: Latest<(Kind, Result<Vec<String>, String>)>,
    pub listed_cli_models: Option<(Kind, Result<Vec<String>, String>)>,
    /// The provider and program the last list request was for, so a changed Program lists again.
    cli_models_for: Option<(Kind, std::path::PathBuf)>,
    pub disabled: Vec<(Kind, String)>,
    /// CLI versions with a saved first-use check (ADR 0012), as a line for the Privacy page.
    pub checked: Vec<(Kind, String)>,
    pub privacy_status: Option<String>,
    shared: Arc<Shared>,
    popup: Option<AppHandle<Popup>>,
    registration: Option<ShortcutId>,
    style_registrations: Vec<Option<ShortcutId>>,
}

impl Default for SettingsUi {
    /// Headless renders and tests: an in-memory store, no running app.
    fn default() -> Self {
        SettingsUi::new(Arc::new(Shared::new(false)), None)
    }
}

impl SettingsUi {
    pub fn new(shared: Arc<Shared>, popup: Option<AppHandle<Popup>>) -> SettingsUi {
        let config = shared.config();
        let mut ui = SettingsUi {
            page: Page::default(),
            sub_page: None,
            advanced_open: false,
            open_select: None,
            launch_at_login: false,
            login_error: None,
            recorder: ShortcutRecorderState::new(config.hotkey.as_deref().and_then(|h| h.parse().ok())),
            style_recorders: (0..STYLE_SLOTS)
                .map(|i| {
                    let saved = config.style_hotkeys.get(i).cloned().flatten();
                    ShortcutRecorderState::new(saved.and_then(|h| h.parse().ok()))
                })
                .collect(),
            hotkey_test: HotkeyTest::Idle,
            conflict_owner: None,
            endpoint: TextEdit::new(&config.local_endpoint),
            allow_network: config.local_allow_network,
            api_key: TextEdit::default(),
            api_key_saved: shared.api_key_saved(),
            local_model: TextEdit::new(&config.local_model),
            pi_model: TextEdit::new(&config.pi_model),
            opencode_model: TextEdit::new(&config.opencode_model),
            claude_model: TextEdit::new(&config.claude_model),
            codex_model: TextEdit::new(&config.codex_model),
            cli_program: program_edit(&config, config.provider),
            custom_style: TextEdit::new(&config.custom_style),
            provider_choice: config.provider,
            update_channel: UpdateChannel::default(),
            provider_status: None,
            models: Latest::default(),
            listed_models: None,
            cli_models: Latest::default(),
            listed_cli_models: None,
            cli_models_for: None,
            disabled: Vec::new(),
            checked: Vec::new(),
            privacy_status: None,
            config,
            shared,
            popup,
            registration: None,
            style_registrations: vec![None; STYLE_SLOTS],
        };
        ui.refresh_disabled();
        ui.refresh_launch_at_login();
        ui
    }

    /// A sidebar press: the new page opens at its top, with no fold or list left open.
    pub fn select_page(&mut self, page: Page) {
        self.page = page;
        self.sub_page = None;
        self.advanced_open = false;
        self.open_select = None;
        // The popup saves first-use verdicts while Settings stays open.
        if page == Page::Privacy {
            self.refresh_disabled();
        }
    }

    pub fn toggle_select(&mut self, key: &'static str) {
        self.open_select = if self.open_select == Some(key) { None } else { Some(key) };
    }

    /// Only a running app asks macOS: headless renders and tests have no bundle to register.
    pub fn refresh_launch_at_login(&mut self) {
        #[cfg(target_os = "macos")]
        if self.popup.is_some() {
            self.launch_at_login = crate::mac::login::is_enabled();
        }
    }

    /// In headless renders and tests the switch only flips: there is no bundle to register.
    pub fn set_launch_at_login(&mut self, on: bool) {
        #[cfg(target_os = "macos")]
        let result = if self.popup.is_some() { crate::mac::login::set_enabled(on) } else { Ok(()) };
        #[cfg(not(target_os = "macos"))]
        let result: Result<(), String> = Ok(());
        match result {
            Ok(()) => {
                self.launch_at_login = on;
                self.login_error = None;
            }
            Err(error) => self.login_error = Some(error),
        }
    }

    pub fn set_waker(&mut self, waker: rune::Waker) {
        self.models.set_waker(waker.clone());
        self.cli_models.set_waker(waker);
        // Needs the waker: a list asked for before it would never wake the window.
        self.list_cli_models();
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        if let Some(models) = self.models.take() {
            self.listed_models = Some(models);
            changed = true;
        }
        if let Some(listed) = self.cli_models.take() {
            self.listed_cli_models = Some(listed);
            changed = true;
        }
        changed
    }

    /// Asks the chosen CLI provider for its models, on a worker: finding the CLI reads the login
    /// shell's PATH, and a list can take seconds. A list is reused only for the same provider and
    /// saved program, and only when it worked: a failed list is asked again on the next call.
    pub fn list_cli_models(&mut self) {
        let Some(kind) = self.provider_choice.filter(|kind| *kind != Kind::Local) else { return };
        let program = match self.config.cli_program(kind) {
            Ok(Some(path)) => path,
            _ => kind.key().into(),
        };
        let key = Some((kind, program.clone()));
        let failed = self.listed_cli_models.as_ref().is_some_and(|(_, result)| result.is_err());
        if self.cli_models_for == key && !failed {
            return;
        }
        self.cli_models_for = key;
        let Some(home) = rune_core::env::var("HOME").map(std::path::PathBuf::from) else {
            // No request starts, so the row must not say it is loading.
            let error = t!("cli.list_failed", name = kind.name(), error = t!("cli.list_no_home"));
            self.listed_cli_models = Some((kind, Err(error)));
            return;
        };
        self.listed_cli_models = None;
        self.cli_models.request((kind, program, home), |(kind, program, home)| {
            (kind, crate::provider::list_cli_models(kind, &program, &home))
        });
    }

    pub fn pick_cli_model(&mut self, kind: Kind, model: &str) {
        *self.model_edit(kind) = TextEdit::new(model);
    }

    fn model_edit(&mut self, kind: Kind) -> &mut TextEdit {
        match kind {
            Kind::Local => &mut self.local_model,
            Kind::Pi => &mut self.pi_model,
            Kind::OpenCode => &mut self.opencode_model,
            Kind::ClaudeCode => &mut self.claude_model,
            Kind::Codex => &mut self.codex_model,
        }
    }

    /// At launch: registers the saved hotkeys. A failure leaves the chord shown with its error.
    pub fn register_saved(&mut self) {
        let slots = std::iter::once(Slot::Main).chain((0..STYLE_SLOTS).map(Slot::Style));
        for slot in slots {
            let Some(shortcut) = self.recorder_mut(slot).shortcut().cloned() else { continue };
            if self.register(slot, Some(&shortcut)).is_err() {
                self.recorder_mut(slot).mark_unregistered();
            }
        }
    }

    pub fn change_hotkey(&mut self, next: Option<&Shortcut>) -> Result<(), ShortcutError> {
        self.change_shortcut(Slot::Main, next)
    }

    pub fn change_style_hotkey(&mut self, index: usize, next: Option<&Shortcut>) -> Result<(), ShortcutError> {
        self.change_shortcut(Slot::Style(index), next)
    }

    /// A recorder's change: refuse popup chords and chords another Retone shortcut uses,
    /// register the new chord, then save it.
    fn change_shortcut(&mut self, slot: Slot, next: Option<&Shortcut>) -> Result<(), ShortcutError> {
        if let Some(chord) = next {
            let name = chord.to_string();
            if !["ctrl+", "alt+", "super+"].iter().any(|m| name.contains(m)) {
                return Err(ShortcutError::InvalidAccelerator(t!("settings.shortcut.needs_modifier").into()));
            }
            if POPUP_CHORDS.contains(&name.as_str()) {
                return Err(ShortcutError::InvalidAccelerator(t!("settings.shortcut.popup_uses").into()));
            }
            if let Some(owner) = self.retone_owner(&name, slot) {
                return Err(ShortcutError::InvalidAccelerator(t!("settings.shortcut.retone_uses", owner = owner)));
            }
        }
        let result = self.register(slot, next);
        self.conflict_owner = match (&result, next, &self.popup) {
            (Err(ShortcutError::Conflict), Some(chord), Some(popup)) => popup.shortcut_owner(chord),
            _ => None,
        };
        result?;
        let saved = next.map(|chord| chord.to_string());
        match slot {
            Slot::Main => self.config.hotkey = saved,
            Slot::Style(index) => {
                self.config.style_hotkeys.resize(STYLE_SLOTS, None);
                self.config.style_hotkeys[index] = saved;
            }
        }
        self.save();
        Ok(())
    }

    /// The other Retone shortcut that already uses `chord`, named for the error message.
    fn retone_owner(&self, chord: &str, slot: Slot) -> Option<String> {
        if slot != Slot::Main && self.config.hotkey.as_deref() == Some(chord) {
            return Some(t!("settings.shortcut.main_name").into());
        }
        let names = view::style_names();
        self.config.style_hotkeys.iter().enumerate().find_map(|(index, saved)| {
            (slot != Slot::Style(index) && saved.as_deref() == Some(chord)).then(|| {
                t!("settings.shortcut.style_name", name = names.get(index).copied().unwrap_or(t!("style.custom")))
            })
        })
    }

    fn recorder_mut(&mut self, slot: Slot) -> &mut ShortcutRecorderState {
        match slot {
            Slot::Main => &mut self.recorder,
            Slot::Style(index) => &mut self.style_recorders[index],
        }
    }

    /// Registers `next` before dropping the old chord, so a refused chord keeps the old one.
    fn register(&mut self, slot: Slot, next: Option<&Shortcut>) -> Result<(), ShortcutError> {
        let popup = self.popup.as_ref().ok_or(ShortcutError::NotRunning)?;
        let new = next
            .map(|chord| match slot {
                Slot::Main => popup.register_shortcut(chord.clone(), |p: &mut Popup, tx: &mut Tx| p.on_hotkey(tx)),
                Slot::Style(index) => popup
                    .register_shortcut(chord.clone(), move |p: &mut Popup, tx: &mut Tx| p.on_style_hotkey(index, tx)),
            })
            .transpose()?;
        let current = match slot {
            Slot::Main => &mut self.registration,
            Slot::Style(index) => &mut self.style_registrations[index],
        };
        if let Some(old) = *current
            && let Err(error) = popup.unregister_shortcut(old)
        {
            if let Some(new) = new {
                popup.unregister_shortcut(new).ok();
            }
            return Err(error);
        }
        *current = new;
        Ok(())
    }

    pub fn start_hotkey_test(&mut self) {
        self.shared.set_testing(true);
        self.hotkey_test = HotkeyTest::Waiting;
    }

    /// Called from the popup when the armed test press arrives.
    pub fn hotkey_tested(&mut self) {
        self.hotkey_test = HotkeyTest::Passed;
    }

    pub fn choose_provider(&mut self, choice: Option<Kind>) {
        self.provider_choice = choice;
        self.cli_program = program_edit(&self.config, choice);
        self.provider_status = None;
        self.list_cli_models();
    }

    /// Validates the Provider page and saves it only when valid.
    pub fn save_provider(&mut self) {
        let mut next = self.config.clone();
        next.provider = self.provider_choice;
        next.local_endpoint = self.endpoint.text.trim().to_string();
        next.local_allow_network = self.allow_network;
        next.local_model = self.local_model.text.trim().to_string();
        next.pi_model = self.pi_model.text.trim().to_string();
        next.opencode_model = self.opencode_model.text.trim().to_string();
        next.claude_model = self.claude_model.text.trim().to_string();
        next.codex_model = self.codex_model.text.trim().to_string();
        if let Some(kind) = next.provider.filter(|kind| *kind != Kind::Local) {
            let program = self.cli_program.text.trim();
            if program.is_empty() {
                next.cli_programs.remove(kind.key());
            } else {
                next.cli_programs.insert(kind.key().to_string(), program.to_string());
            }
        }
        let checked = match next.provider {
            None => Ok(t!("settings.provider.saved_none").to_string()),
            Some(_) => {
                next.provider().map(|p| t!("settings.provider.saved", provider = p.kind().name(), model = p.model()))
            }
        };
        let new_key = self.api_key.text.trim().to_string();
        let checked = checked.and_then(|saved| {
            if !new_key.is_empty() {
                self.shared.set_api_key(Some(&new_key))?;
                self.api_key = TextEdit::default();
                self.api_key_saved = true;
            }
            Ok(saved)
        });
        if checked.is_ok() {
            self.config = next;
            self.save();
            // A new Program path, or a retry after a failed list.
            self.list_cli_models();
        }
        self.provider_status = Some(checked);
    }

    /// The popup saved another provider: show the saved choice and its model. Only that
    /// provider's model field changes, so unsaved edits in the others stay.
    pub fn reload_choice(&mut self, kind: Kind) {
        self.config = self.shared.config();
        self.provider_choice = self.config.provider;
        self.cli_program = program_edit(&self.config, self.provider_choice);
        self.list_cli_models();
        let (field, model) = match kind {
            Kind::Local => (&mut self.local_model, &self.config.local_model),
            Kind::Pi => (&mut self.pi_model, &self.config.pi_model),
            Kind::OpenCode => (&mut self.opencode_model, &self.config.opencode_model),
            Kind::ClaudeCode => (&mut self.claude_model, &self.config.claude_model),
            Kind::Codex => (&mut self.codex_model, &self.config.codex_model),
        };
        *field = TextEdit::new(model);
    }

    pub fn remove_api_key(&mut self) {
        let result = self.shared.set_api_key(None).map(|()| t!("settings.provider.key_removed").to_string());
        if result.is_ok() {
            self.api_key_saved = false;
        }
        self.provider_status = Some(result);
    }

    pub fn list_local_models(&mut self) {
        // A key typed but not saved yet is used as is; otherwise the saved one, read in the worker.
        let typed = Some(self.api_key.text.trim().to_string()).filter(|key| !key.is_empty());
        let request = (self.endpoint.text.clone(), self.allow_network, typed, self.shared.clone());
        self.listed_models = None;
        self.models.request(request, |(endpoint, allow_network, typed, shared)| {
            let key = typed.or_else(|| shared.api_key()).map(local::ApiKey);
            local::list_models(&endpoint, allow_network, key.as_ref())
        });
    }

    pub fn pick_local_model(&mut self, model: &str) {
        self.local_model = TextEdit::new(model);
    }

    /// Fills the Model field with a recommended model's ID for the current server, then goes back
    /// to the Provider page, where Save keeps it.
    pub fn use_recommended(&mut self, index: usize) {
        self.local_model = TextEdit::new(local::recommended_id(&local::RECOMMENDED[index], self.endpoint.text.trim()));
        self.sub_page = None;
    }

    pub fn set_default_style(&mut self, index: usize) {
        self.config.default_style = index;
        self.save();
    }

    pub fn save_custom_style(&mut self) {
        self.config.custom_style = self.custom_style.text.trim().to_string();
        self.save();
        self.sub_page = None;
    }

    /// Saved on its own, and the switch moves only when the write succeeds: `on_service` reads
    /// the saved value, so the switch must never show Off while requests still get through.
    pub fn set_services_enabled(&mut self, on: bool) {
        if self.shared.prefs().set("services_enabled", &serde_json::json!(on)).is_ok() {
            self.config.services_enabled = on;
        }
    }

    pub fn set_theme(&mut self, theme: crate::theme::Theme) {
        self.config.theme = theme;
        self.save();
    }

    pub fn revoke_consent(&mut self) {
        let result = consent::revoke_all(&mut self.shared.prefs());
        self.privacy_status = Some(match result {
            Ok(()) => t!("settings.privacy.revoked").into(),
            Err(error) => t!("settings.privacy.save_failed", error = error),
        });
    }

    /// The user read the warning naming the folder and turns the adapter on again.
    pub fn enable_adapter(&mut self, kind: Kind) {
        consent::enable(&mut self.shared.prefs(), kind).ok();
        self.refresh_disabled();
    }

    pub fn refresh_disabled(&mut self) {
        let prefs = self.shared.prefs();
        self.disabled = crate::provider::KINDS
            .into_iter()
            .filter(|kind| *kind != Kind::Local)
            .filter_map(|kind| consent::disabled_reason(&prefs, kind).map(|reason| (kind, reason)))
            .collect();
        self.checked = crate::provider::KINDS
            .into_iter()
            .filter_map(|kind| {
                let verdicts = consent::verdicts(&prefs, kind, crate::provider::check_revision(kind)?);
                let line = verdicts
                    .iter()
                    .filter_map(|(version, verdict)| match verdict {
                        consent::Verdict::Passed => Some(t!("settings.privacy.check_passed", version = version)),
                        consent::Verdict::Failed(entry) => {
                            Some(t!("settings.privacy.check_failed", version = version, entry = entry))
                        }
                        consent::Verdict::Accepted(entry) => {
                            Some(t!("settings.privacy.check_accepted", version = version, entry = entry))
                        }
                        consent::Verdict::Allowed => None,
                    })
                    .collect::<Vec<_>>();
                (!line.is_empty()).then(|| (kind, line.join(" ")))
            })
            .collect();
    }

    /// Privacy → Check again: every saved first-use verdict of `kind` is forgotten.
    pub fn check_again(&mut self, kind: Kind) {
        let result = consent::clear_verdicts(&mut self.shared.prefs(), kind);
        match result {
            Ok(()) => self.refresh_disabled(),
            Err(error) => self.privacy_status = Some(t!("settings.privacy.save_failed", error = error)),
        }
    }

    fn save(&mut self) {
        // A failed write keeps the change for this session; the next save tries again.
        self.config.save(&mut self.shared.prefs()).ok();
    }
}

/// A named state for `--window settings --scene NAME`.
type Scene = (&'static str, fn(&mut SettingsUi));

pub const SCENES: &[Scene] = &[
    ("general", |s| s.recorder = ShortcutRecorderState::new("alt+super+r".parse().ok())),
    ("general-voiceover", |s| s.recorder = ShortcutRecorderState::new("ctrl+alt+shift+super+l".parse().ok())),
    ("general-advanced", |s| s.advanced_open = true),
    ("general-services-off", |s| s.config.services_enabled = false),
    ("general-theme-open", |s| s.open_select = Some("theme")),
    ("general-light", |s| s.config.theme = crate::theme::Theme::Light),
    ("provider-local", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::Local);
        s.local_model = TextEdit::new("qwen2.5:7b");
        s.listed_models = Some(Ok(vec!["qwen2.5:0.5b".into(), "qwen2.5:7b".into()]));
    }),
    ("provider-local-network", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::Local);
        s.allow_network = true;
        s.endpoint = TextEdit::new("http://box.tailnet.ts.net:11434/v1");
        s.local_model = TextEdit::new("qwen2.5:7b");
    }),
    ("provider-llama-cpp", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::Local);
        s.endpoint = TextEdit::new(local::LLAMA_CPP);
        s.api_key_saved = true;
        s.local_model = TextEdit::new("/Users/me/models/qwen2.5-3b-instruct-q4_k_m.gguf");
        s.listed_models = Some(Ok(vec!["/Users/me/models/qwen2.5-3b-instruct-q4_k_m.gguf".into()]));
    }),
    ("provider-address", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::Local);
        s.sub_page = Some(SubPage::Address);
    }),
    ("provider-recommended", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::Local);
        s.endpoint = TextEdit::new(local::LLAMA_APP);
        s.sub_page = Some(SubPage::Recommended);
    }),
    ("provider-llama-app", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::Local);
        s.endpoint = TextEdit::new(local::LLAMA_APP);
        s.local_model = TextEdit::new("Qwen/Qwen2.5-3B-Instruct-GGUF:Q4_K_M");
        s.listed_models =
            Some(Ok(vec!["Qwen/Qwen2.5-3B-Instruct-GGUF:Q4_K_M".into(), "ggml-org/gpt-oss-20b-GGUF:MXFP4".into()]));
    }),
    ("provider-opencode", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::OpenCode);
        s.opencode_model = TextEdit::new("opencode/beam-free");
        s.provider_status = Some(Ok("Saved: OpenCode · opencode/beam-free".into()));
        s.advanced_open = true;
    }),
    ("provider-pi-models", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::Pi);
        s.pi_model = TextEdit::new("haiku");
        let models = [
            "anthropic/claude-haiku-5-5",
            "anthropic/claude-sonnet-5-5",
            "ollama/qwen2.5:7b",
            "openrouter/claude-haiku-5",
        ];
        s.listed_cli_models = Some((Kind::Pi, Ok(models.iter().map(|m| m.to_string()).collect())));
    }),
    ("provider-codex-models", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::Codex);
        let models = ["gpt-6.2-sol", "gpt-6.2-astra", "gpt-6-astra", "gpt-6.1-sol", "gpt-6.1-terra", "gpt-6-luna"];
        s.listed_cli_models = Some((Kind::Codex, Ok(models.iter().map(|m| m.to_string()).collect())));
    }),
    ("provider-claude", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::ClaudeCode);
        s.claude_model = TextEdit::new("claude-haiku-5-5");
    }),
    ("provider-program-invalid", |s| {
        s.page = Page::Provider;
        s.provider_choice = Some(Kind::Pi);
        s.pi_model = TextEdit::new("ollama/qwen2.5:7b");
        s.cli_program = TextEdit::new("~/.bun/bin/pi");
        s.save_provider();
    }),
    ("styles", |s| s.page = Page::Styles),
    ("styles-shortcuts", |s| {
        s.page = Page::Styles;
        s.style_recorders[1] = ShortcutRecorderState::new("ctrl+alt+2".parse().ok());
    }),
    ("styles-custom", |s| {
        s.page = Page::Styles;
        s.sub_page = Some(SubPage::CustomStyle);
        s.custom_style = TextEdit::new("Make it friendly and short.");
    }),
    ("styles-lotus", |s| {
        s.page = Page::Styles;
        s.config.theme = crate::theme::Theme::KanagawaLotus;
    }),
    ("privacy-checked-versions", |s| {
        s.page = Page::Privacy;
        s.checked = vec![
            (Kind::Pi, "1.8.0: passed. 1.9.0: saved files (sessions), not used.".into()),
            (Kind::ClaudeCode, "2.1.332: passed.".into()),
            (Kind::Codex, "0.172.0: saved files (goals_1.sqlite), used anyway.".into()),
        ];
    }),
    ("privacy-adapter-disabled", |s| {
        s.page = Page::Privacy;
        s.disabled = vec![(
            Kind::OpenCode,
            "OpenCode saved files during this rewrite, so Retone turned it off. Nothing was deleted. \
             Files may be in ~/.local/share/opencode."
                .into(),
        )];
    }),
];

/// The saved program path of a CLI provider, for the Settings field.
fn program_edit(config: &Config, kind: Option<Kind>) -> TextEdit {
    let saved = kind.and_then(|kind| config.cli_programs.get(kind.key()));
    TextEdit::new(saved.map_or("", String::as_str))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_provider_is_saved_only_when_valid() {
        let mut ui = SettingsUi::default();
        ui.choose_provider(Some(Kind::Local));
        ui.endpoint = TextEdit::new("http://10.0.0.2:11434/v1");
        ui.local_model = TextEdit::new("qwen2.5:7b");
        ui.save_provider();
        assert!(matches!(ui.provider_status, Some(Err(_))));
        assert_eq!(ui.shared.config().provider, None, "nothing saved");

        ui.allow_network = true;
        ui.save_provider();
        assert!(matches!(ui.provider_status, Some(Ok(_))), "the LAN address with the opt-in");
        assert!(ui.shared.config().local_allow_network, "the opt-in is saved with the page");

        ui.api_key = TextEdit::new(" key-1 ");
        ui.save_provider();
        assert_eq!(ui.shared.api_key().as_deref(), Some("key-1"), "the key goes to the key store");
        assert!(ui.api_key.text.is_empty() && ui.api_key_saved, "the field clears once saved");
        assert!(!ui.shared.config().local_endpoint.contains("key-1"));
        ui.remove_api_key();
        assert_eq!(ui.shared.api_key(), None);

        ui.endpoint = TextEdit::new(local::OLLAMA);
        ui.save_provider();
        assert!(matches!(ui.provider_status, Some(Ok(_))));
        assert_eq!(ui.shared.config().provider, Some(Kind::Local));
        assert_eq!(ui.shared.config().local_model, "qwen2.5:7b");
    }

    #[test]
    fn chords_without_a_modifier_or_used_by_the_popup_are_refused() {
        let mut ui = SettingsUi::default();
        for chord in ["shift+r", "super+c", "super+r"] {
            let shortcut: Shortcut = chord.parse().expect("parse");
            assert!(matches!(ui.change_hotkey(Some(&shortcut)), Err(ShortcutError::InvalidAccelerator(_))), "{chord}");
        }
        assert_eq!(ui.shared.config().hotkey, None);
    }

    #[test]
    fn a_chord_used_by_another_retone_shortcut_is_refused() {
        let mut ui = SettingsUi::default();
        ui.config.hotkey = Some("alt+super+r".into());
        ui.config.style_hotkeys = vec![None, Some("ctrl+alt+2".into())];
        let main: Shortcut = "alt+super+r".parse().expect("parse");
        let concise: Shortcut = "ctrl+alt+2".parse().expect("parse");
        let refused =
            |result| matches!(result, Err(ShortcutError::InvalidAccelerator(reason)) if reason.contains("Retone uses"));
        assert!(refused(ui.change_style_hotkey(0, Some(&main))), "a style cannot take the main chord");
        assert!(refused(ui.change_style_hotkey(0, Some(&concise))), "nor another style's chord");
        assert!(refused(ui.change_hotkey(Some(&concise))), "the main shortcut cannot take a style's chord");
        // Its own chord is not a duplicate: it reaches registration (no running app here).
        assert!(matches!(ui.change_style_hotkey(1, Some(&concise)), Err(ShortcutError::NotRunning)));
    }

    #[test]
    fn the_test_row_turns_green_on_the_next_press() {
        let mut ui = SettingsUi::default();
        ui.start_hotkey_test();
        assert_eq!(ui.hotkey_test, HotkeyTest::Waiting);
        assert!(ui.shared.take_testing(), "the next press is used up by the test");
        assert!(!ui.shared.take_testing());
        ui.hotkey_tested();
        assert_eq!(ui.hotkey_test, HotkeyTest::Passed);
    }
}
