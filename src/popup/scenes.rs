//! Headless scenes for every popup state: `retone --window popup --snap out.png --scene NAME`.
//! Each scene sets the flow state directly; no provider, AX or pasteboard work runs.

use super::Popup;
use crate::flow::{Notice, Phase, State};
use crate::input::Refusal;
use crate::provider::{ErrorKind, Failure, Provider};
use crate::styles::Style;
use crate::theme::Theme;
use rune::machine::Attempt;

const ORIGINAL: &str = "hi team, the meeting are moved to tuesday because of some reasons, pls update ur calendars";
const REQUEST: &str = "https://youtu.be/UA3qEfR11zM Tell me more about formal verification from this video";
const REWRITE: &str = "Hi team, the meeting has moved to Tuesday. Please update your calendars.";

fn with_provider(p: &mut Popup) {
    p.provider = Some(Provider::Local { endpoint: crate::provider::local::OLLAMA.into(), model: "qwen2.5:7b".into() });
    // Settings as saved, so ⌘P in a `--script` run has providers to offer.
    p.config.provider = Some(crate::provider::Kind::Local);
    p.config.local_model = "qwen2.5:7b".into();
    p.config.local_endpoint = crate::provider::local::OLLAMA.into();
    p.config.pi_model = "anthropic/claude-haiku-5-5".into();
}

fn previewing(p: &mut Popup, phase: Phase, can_replace: bool) {
    with_provider(p);
    p.flow.state =
        State::Previewing { attempt: Attempt(1), original: ORIGINAL.into(), style: Style::Clear, phase, can_replace };
}

fn failed(p: &mut Popup, failure: Failure) {
    previewing(p, Phase::Failed(failure), true);
}

/// A named state for `--scene`, as Rune's `AppSpec::scenes` takes it.
type Scene = (&'static str, fn(&mut Popup));

pub const SCENES: &[Scene] = &[
    ("preview-example", |p| previewing(p, Phase::Ready(REWRITE.into()), true)),
    ("preview-lotus", |p| {
        p.config.theme = Theme::KanagawaLotus;
        previewing(p, Phase::Ready(REWRITE.into()), true);
    }),
    // Summarize: ↩ copies, Replace moves to ⌘↩; Custom set, so More lists it.
    ("summary-example", |p| {
        previewing(p, Phase::Ready("The meeting moved to Tuesday; update your calendars.".into()), true);
        p.config.custom_style = "Make it friendly and short.".into();
        if let State::Previewing { style, .. } = &mut p.flow.state {
            *style = Style::Summarize;
        }
    }),
    // An expansion past twice the words: the note asks for a retry; the answer is not cut.
    ("expand-too-long-example", |p| {
        let long = "Hi team, I would like to let you know that the meeting has now been moved to Tuesday, because \
                    of a few reasons that came up this week. So, please take a moment to update your calendars, \
                    so that everyone is in the right place at the right time, and nobody misses it. Thank you all.";
        previewing(p, Phase::Ready(long.into()), true);
        if let State::Previewing { style, .. } = &mut p.flow.state {
            *style = Style::Expand;
        }
    }),
    // TL;DR: the full form on a long selection (only its first lines show); ↩ copies like Summarize.
    ("tldr-example", |p| {
        let tldr = "TL;DR — Quarterly support review\n\nSupport slowed as tickets rose after the pricing change, \
                    and three fixes could bring reply times back down.\n\nKey takeaways:\n\
                    - More tickets: Volume rose 18 percent, mostly about the new plans.\n\
                    - Slower replies: First replies went from 4 to 7 hours.\n\
                    - Hidden chat: The widget helps, but most customers never find it.\n\
                    - Slow refunds: Every refund needs a manager.\n\nThe takeaway: Show the chat widget \
                    everywhere, let agents approve small refunds and update the macros.";
        previewing(p, Phase::Ready(tldr.into()), true);
        p.config.custom_style = "Make it friendly and short.".into();
        if let State::Previewing { style, original, .. } = &mut p.flow.state {
            *style = Style::Tldr;
            *original = "Quarterly support review. Ticket volume rose 18 percent this quarter, mostly after the \
                         March pricing change. Average first reply time went from 4 hours to 7 hours. The new chat \
                         widget helped, but it is hidden on the billing page. Refund requests take too long, since \
                         every refund needs a manager's approval. The macros are out of date."
                .into();
        }
    }),
    // The More list open over a preview, with Custom set so its last row shows.
    ("more-example", |p| {
        previewing(p, Phase::Ready(REWRITE.into()), true);
        p.config.custom_style = "Make it friendly and short.".into();
        p.more = Some(0);
    }),
    ("bullets-example", |p| {
        previewing(p, Phase::Ready("- The meeting moved to Tuesday.\n- Please update your calendars.".into()), true);
        if let State::Previewing { style, .. } = &mut p.flow.state {
            *style = Style::Bullets;
        }
    }),
    ("loading-example", |p| previewing(p, Phase::Loading, true)),
    ("waiting-example", |p| previewing(p, Phase::Waiting, true)),
    ("streaming-example", |p| previewing(p, Phase::Streaming("Hi team, the meeting has moved to Tue".into()), true)),
    ("error-example", |p| failed(p, Failure::new(ErrorKind::Timeout, "No answer within 60 s."))),
    // The screenshot case: a request with a link, answered instead of rewritten.
    ("error-too-long-example", |p| {
        let answer = "- Formal verification proves that a program meets its specification.\n- It uses \
                      mathematical logic instead of tests...";
        failed(p, Failure::too_long(answer.into()));
        if let State::Previewing { original, style, .. } = &mut p.flow.state {
            *original = REQUEST.into();
            *style = Style::Bullets;
        }
    }),
    ("dropped-example", |p| {
        let answer = "- Formal verification proves that a program meets its specification.\n- It uses \
                      mathematical logic instead of tests, so it covers every input.";
        previewing(p, Phase::Dropped(answer.into()), false);
        if let State::Previewing { original, style, .. } = &mut p.flow.state {
            *original = REQUEST.into();
            *style = Style::Bullets;
        }
    }),
    ("error-unreachable-example", |p| {
        let message = "Cannot reach the local server. Is Ollama, LM Studio, llama-server or Llama.app running?";
        failed(p, Failure::new(ErrorKind::Unreachable, message));
    }),
    ("error-setup-example", |p| {
        let message = "Pi 1.8.0 is not verified for no-history use. Retone supports Pi 1.5.2, 1.6.0, 1.6.1, 1.7.0. \
                       Choose another provider or keep a verified version.";
        failed(p, Failure::new(ErrorKind::Setup, message));
        p.provider = Some(Provider::Pi { model: "anthropic/claude-haiku-5-5".into() });
    }),
    ("new-version-example", |p| {
        let message = "Pi 1.8.0 is new to Retone. Retone can check it on this rewrite: Pi runs with a private copy \
                       of its settings, and Retone keeps no answer if it saves anything.";
        failed(p, Failure::new_version("1.8.0".into(), message));
        p.provider = Some(Provider::Pi { model: "anthropic/claude-haiku-5-5".into() });
    }),
    ("check-failed-example", |p| {
        let message = "Codex 0.172.0 saved files during Retone's check (goals_1.sqlite). Those files can hold the \
                       text you rewrite, so Retone does not use this version. Nothing was deleted.";
        failed(p, Failure::check_failed("0.172.0".into(), message));
        p.provider = Some(Provider::Codex { model: "gpt-6-luna".into() });
    }),
    ("error-pi-no-login-example", |p| {
        let message = "Pi 1.6.0 has no login for opencode-go. Run pi in Terminal and use /login, or switch model.";
        failed(p, Failure::new(ErrorKind::Setup, message));
        p.provider = Some(Provider::Pi { model: "opencode-go/hy4-flash-free".into() });
    }),
    ("new-version-claude-example", |p| {
        let message = "Claude Code 2.1.332 is new to Retone. Retone can check it on this rewrite: Claude Code runs \
                       with a private copy of its settings, and Retone keeps no answer if it saves anything.";
        failed(p, Failure::new_version("2.1.332".into(), message));
        p.provider = Some(Provider::ClaudeCode { model: "haiku".into() });
    }),
    ("error-empty-example", |p| failed(p, Failure::new(ErrorKind::Empty, "The model returned no text."))),
    ("too-long-example", |p| {
        with_provider(p);
        p.flow.state = State::Notice(Notice::Refused(Refusal::TooLong { chars: 2431 }));
    }),
    ("secure-field-example", |p| {
        with_provider(p);
        p.flow.state = State::Notice(Notice::Refused(Refusal::SecureField));
    }),
    ("no-permission-example", |p| {
        p.clipboard_only = true;
        previewing(p, Phase::Ready(REWRITE.into()), false);
    }),
    ("clipboard-no-selection", |p| {
        p.from_clipboard = true;
        previewing(p, Phase::Ready(REWRITE.into()), false);
    }),
    // A Copy-only app (a terminal) or a field that cannot be checked again.
    ("copy-only-example", |p| previewing(p, Phase::Ready(REWRITE.into()), false)),
    ("replace-failed-example", |p| {
        previewing(p, Phase::Ready(REWRITE.into()), false);
        p.flow.apply_error = Some("the selection changed".into());
    }),
    ("no-provider-example", |p| {
        p.provider_problem = Some("Choose a provider in Settings.".into());
        p.flow.state = State::Notice(Notice::NoProvider);
    }),
    ("adapter-disabled-example", |p| {
        p.provider_problem = Some(
            "OpenCode saved files during this rewrite, so Retone turned it off. Nothing was deleted. \
             Files may be in ~/.local/share/opencode."
                .into(),
        );
        p.flow.state = State::Notice(Notice::NoProvider);
    }),
    ("provider-picker", |p| {
        previewing(p, Phase::Ready(REWRITE.into()), true);
        let local =
            |model: &str| Provider::Local { endpoint: crate::provider::local::OLLAMA.into(), model: model.into() };
        let choices = vec![
            local("qwen2.5:7b"),
            local("llama3.2:1b"),
            Provider::Pi { model: "anthropic/claude-haiku-5-5".into() },
        ];
        p.picker = Some(super::Picker { choices, selected: 2, listing: false, setup: Vec::new() });
    }),
    ("provider-picker-setup", |p| {
        previewing(p, Phase::Ready(REWRITE.into()), true);
        let choices = vec![Provider::Pi { model: "anthropic/claude-haiku-5-5".into() }];
        let setup = vec![crate::provider::Kind::ClaudeCode, crate::provider::Kind::Codex];
        p.picker = Some(super::Picker { choices, selected: 1, listing: false, setup });
    }),
    ("consent-example", |p| {
        p.provider = Some(Provider::OpenCode { model: "opencode/beam-free".into() });
        p.flow.state = State::AwaitingConsent { original: ORIGINAL.into(), style: Style::Clear };
    }),
];
