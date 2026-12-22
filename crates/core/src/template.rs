//! Reads from a model's own Jinja template how much it can be asked to think, for when Ollama does
//! not say. Only the few forms that templates use are known; anything else gives nothing.

use crate::host::Levels;

/// From the least to the most. Templates list them in any order.
const ORDER: [&str; 8] = ["off", "none", "minimal", "low", "medium", "high", "xhigh", "max"];

/// The levels that the template accepts. None at all if it does not say.
pub(crate) fn levels(template: &str) -> Levels {
    // `reasoning_effort not in ('high', 'low')`: what follows refuses everything else.
    let mut levels = after(template, "reasoning_effort", "not in")
        .and_then(|rest| rest.strip_prefix(['(', '[']))
        .map_or_else(Vec::new, quoted_list);
    let switch = template.contains("enable_thinking");
    if levels.is_empty() {
        if !switch {
            return Levels::default();
        }
        // Without the switch these templates let the model think.
        let on = after(template, "enable_thinking", "is false").is_some();
        let default = if on { "on" } else { "" }.to_owned();
        return Levels { levels: vec!["off".into(), "on".into()], default, from_template: true };
    }
    if switch && !levels.iter().any(|level| level == "off" || level == "none") {
        levels.push("off".into());
    }
    levels
        .sort_by_key(|level| ORDER.iter().position(|known| known == level).unwrap_or(ORDER.len()));
    // `reasoning_effort | default('high')`, or `… if reasoning_effort is not none else 'high'`.
    let default = after(template, "reasoning_effort", "|")
        .and_then(|rest| quoted(rest.strip_prefix("default")?.trim_start().strip_prefix('(')?))
        .or_else(|| after(template, "reasoning_effort", "is not none else").and_then(quoted))
        .filter(|default| levels.contains(default))
        .unwrap_or_default();
    Levels { levels, default, from_template: true }
}

/// What comes after `name` and `next`, where only spaces are between them.
fn after<'a>(text: &'a str, name: &str, next: &str) -> Option<&'a str> {
    text.match_indices(name).find_map(|(at, _)| {
        Some(text[at + name.len()..].trim_start().strip_prefix(next)?.trim_start())
    })
}

/// The text in quotes that comes first.
fn quoted(text: &str) -> Option<String> {
    let text = text.trim_start();
    let mark = text.chars().next().filter(|mark| matches!(mark, '\'' | '"'))?;
    let (inside, _) = text[1..].split_once(mark)?;
    Some(inside.to_owned())
}

/// Texts in quotes with commas between them, up to the closing bracket. Nothing if it holds more.
fn quoted_list(text: &str) -> Vec<String> {
    let Some((inside, _)) = text.split_once([')', ']']) else { return Vec::new() };
    let items = inside.trim().trim_end_matches(',').split(',').map(quoted);
    items.collect::<Option<_>>().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(template: &str) -> (String, String) {
        let found = levels(template);
        assert_eq!(found.from_template, !found.levels.is_empty());
        (found.levels.join(" "), found.default)
    }

    #[test]
    fn levels_are_read_from_the_check_that_refuses_others() {
        let template = "{%- set reasoning_effort = reasoning_effort | default(none) -%}
            {%- if reasoning_effort is not none and reasoning_effort not in ('xhigh', 'high', 'low', 'off') -%}
            {%- set effort = reasoning_effort if reasoning_effort is not none else 'high' -%}
            {%- if enable_thinking -%}";
        assert_eq!(read(template), ("off low high xhigh".into(), "high".into()));
        let template = "{%- if enable_thinking is undefined or enable_thinking is true %}
            {%- set resolved_reasoning_effort = reasoning_effort|default('xhigh') %}
            {%- if resolved_reasoning_effort not in (\"xhigh\", \"medium\", \"low\",) %}";
        assert_eq!(read(template), ("off low medium xhigh".into(), "xhigh".into()));
        // No switch, so it cannot be turned off; and a default that is not one of the levels.
        let template = "{% set e = reasoning_effort|default('auto') %}
            {% if reasoning_effort not in ['new', 'low'] %}";
        assert_eq!(read(template), ("low new".into(), String::new()));
    }

    #[test]
    fn a_switch_alone_is_off_or_on() {
        let template = "{%- if enable_thinking is defined and enable_thinking is false %}";
        assert_eq!(read(template), ("off on".into(), "on".into()));
        assert_eq!(read("{% if enable_thinking %}"), ("off on".into(), String::new()));
    }

    #[test]
    fn what_is_not_understood_gives_nothing() {
        for template in [
            "",
            "{{ .Prompt }}",
            "{{ reasoning_effort }}",
            "{% if reasoning_effort not in allowed %}",
            "{% if reasoning_effort not in ('low', other) %}",
            "{% if reasoning_effort not in ('low'",
            "reasoning_effort not in (é)",
        ] {
            assert_eq!(read(template), (String::new(), String::new()), "{template}");
        }
    }
}
