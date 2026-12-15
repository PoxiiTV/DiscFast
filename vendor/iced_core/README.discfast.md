# DiscFast's iced_core

iced_core 0.14.0 from crates.io (MIT), with one change, marked `DiscFast port`
in `src/text.rs`: `set_translator` / `translate`, a hook every `Text` and
`Span` passes its fragment through. DiscFast installs a translator that looks
the English text up in `assets/i18n/es.json` (`crates/yapfast-iced-kit/src/i18n.rs`).
The root `Cargo.toml` patches it in through `[patch.crates-io]`.
