//! The rider's model and effort, told to an agent by its session's config options. An agent
//! that offers none is left as it is.

use agent_client_protocol::Agent;
use agent_client_protocol::v1;
use agent_client_protocol::v1::schema::{
    SessionConfigKind, SessionConfigOption, SessionConfigOptionCategory, SessionConfigSelect,
    SessionConfigSelectOption, SessionConfigSelectOptions, SetSessionConfigOptionRequest,
};

use super::connection::Trouble;
use super::failure;
use super::profile::Profile;
use crate::backend::FailureKind;

/// What is to be set.
#[derive(Debug, Clone, Default)]
pub(super) struct Choice {
    /// The model and effort the rider has chosen; empty for none.
    pub(super) riders: (String, String),
}

/// The values of an option, in the order in which they are offered.
fn values(select: &SessionConfigSelect) -> Vec<&SessionConfigSelectOption> {
    match &select.options {
        SessionConfigSelectOptions::Ungrouped(options) => options.iter().collect(),
        SessionConfigSelectOptions::Grouped(groups) => {
            groups.iter().flat_map(|group| &group.options).collect()
        }
        _ => Vec::new(),
    }
}

/// Whether a word of a text, cut where there is no letter or digit, is this one.
fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric())
        .any(|part| part.eq_ignore_ascii_case(word))
}

/// The value for the rider's short name: "sonnet" stands for `claude-sonnet-…` as well, and
/// for a default that says it is one. Which names Claude's adapter offers is not verified.
fn pick<'a>(
    offered: &[&'a SessionConfigSelectOption],
    wanted: &str,
) -> Option<&'a SessionConfigSelectOption> {
    let find = |holds: &dyn Fn(&SessionConfigSelectOption) -> bool| {
        offered.iter().copied().find(|option| holds(option))
    };
    find(&|option| &*option.value.0 == wanted)
        .or_else(|| find(&|option| has_word(&option.value.0, wanted)))
        .or_else(|| find(&|option| has_word(&option.name, wanted)))
        .or_else(|| {
            find(&|option| {
                let about = option.description.as_deref().unwrap_or_default();
                &*option.value.0 == "default" && has_word(about, wanted)
            })
        })
}

/// The option of this category, which also goes by one of these names.
fn option<'a>(
    options: &'a [SessionConfigOption],
    category: &SessionConfigOptionCategory,
    names: &[&str],
) -> Option<(&'a SessionConfigOption, &'a SessionConfigSelect)> {
    let is_it = |option: &&SessionConfigOption| {
        option.category.as_ref() == Some(category) || names.contains(&&*option.id.0)
    };
    let found = options.iter().find(is_it)?;
    match &found.kind {
        SessionConfigKind::Select(select) => Some((found, select)),
        _ => None,
    }
}

/// Sets what differs from what the session has. A model the rider chose and that is not
/// offered is an error; any other choice that cannot be made is left alone.
pub(super) async fn apply(
    agent: &v1::ConnectionTo<Agent>,
    profile: &Profile,
    session: &str,
    mut options: Vec<SessionConfigOption>,
    choice: &Choice,
) -> Result<(), Trouble> {
    let or = |rider: &str, usual: &str| {
        let chosen = if rider.is_empty() { usual } else { rider };
        (chosen.to_owned(), !rider.is_empty())
    };
    let no_model = || Trouble::Failed(failure::of(profile, FailureKind::NoModel));
    let (model, is_riders) = or(&choice.riders.0, &profile.usual.0);
    let (effort, _) = or(&choice.riders.1, &profile.usual.1);
    if !model.is_empty()
        && let Some((found, select)) =
            option(&options, &SessionConfigOptionCategory::Model, &["model"])
    {
        match pick(&values(select), &model) {
            Some(value) if value.value != select.current_value => {
                let request = SetSessionConfigOptionRequest::new(
                    session.to_owned(),
                    found.id.clone(),
                    value.value.clone(),
                );
                match agent.send_request(request).block_task().await {
                    // The efforts on offer can depend on the model.
                    Ok(answer) => options = answer.config_options,
                    Err(error) => match Trouble::of(profile, &error) {
                        Trouble::Failed(failure)
                            if !matches!(
                                failure.kind,
                                FailureKind::NotLoggedIn | FailureKind::UsageLimit
                            ) =>
                        {
                            return Err(no_model());
                        }
                        trouble => return Err(trouble),
                    },
                }
            }
            Some(_) => {}
            None if is_riders => return Err(no_model()),
            None => tracing::debug!("the usual model is not offered"),
        }
    }
    let category = SessionConfigOptionCategory::ThoughtLevel;
    if !effort.is_empty()
        && let Some((found, select)) = option(&options, &category, &["effort", "thought_level"])
        && let Some(value) = values(select)
            .into_iter()
            .find(|option| *option.value.0 == *effort)
        && value.value != select.current_value
    {
        let request = SetSessionConfigOptionRequest::new(
            session.to_owned(),
            found.id.clone(),
            value.value.clone(),
        );
        if let Err(error) = agent.send_request(request).block_task().await
            && let trouble @ Trouble::Closed = Trouble::of(profile, &error)
        {
            return Err(trouble);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(value: &str, name: &str) -> SessionConfigSelectOption {
        SessionConfigSelectOption::new(value.to_owned(), name)
    }

    #[test]
    fn a_short_name_finds_the_value_that_stands_for_it() {
        let offered = [
            option("default", "Default").description("Sonnet, for daily use".to_owned()),
            option("claude-opus-5", "Opus 5"),
            option("opus", "Opus"),
            option("haiku[1m]", "Haiku with a long context"),
        ];
        let offered: Vec<_> = offered.iter().collect();
        let picked = |wanted| pick(&offered, wanted).map(|option| option.value.0.to_string());
        assert_eq!(picked("opus").as_deref(), Some("opus"));
        assert_eq!(picked("haiku").as_deref(), Some("haiku[1m]"));
        assert_eq!(picked("sonnet").as_deref(), Some("default"));
        assert_eq!(picked("fable"), None);
        // Never a part of another word.
        assert_eq!(picked("op"), None);
    }
}
