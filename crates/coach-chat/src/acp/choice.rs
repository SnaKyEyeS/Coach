//! The rider's model and effort, told to an agent by its session's config options, and the
//! session's mode. A rider who has chosen no model gets the profile's default, and none where
//! the profile names none. Either is matched by the agent's own names and never by likeness;
//! where it is not offered the agent's default stays, and he is told.

use agent_client_protocol::Agent;
use agent_client_protocol::v1;
use agent_client_protocol::v1::schema::{
    SessionConfigKind, SessionConfigOption, SessionConfigOptionCategory, SessionConfigSelect,
    SessionConfigSelectOption, SessionConfigSelectOptions, SessionModeState,
    SetSessionConfigOptionRequest, SetSessionModeRequest,
};
use coach_core::model::settings::{COACH_EFFORT, COACH_MODEL, Setting, SettingKind};

use super::connection::Trouble;
use super::failure;
use super::profile::Profile;
use crate::backend::{Choosable, FailureKind, Offers};

/// What is to be set.
#[derive(Debug, Clone, Default)]
pub(super) struct Choice {
    /// The model and effort the rider has chosen; empty for none.
    pub(super) riders: (String, String),
}

/// What can be chosen in a session, as its opening says.
#[derive(Debug, Default)]
pub(super) struct Offered {
    /// The session is a new one: what it has chosen is the agent's own.
    pub(super) is_new: bool,
    pub(super) options: Vec<SessionConfigOption>,
    pub(super) modes: Option<SessionModeState>,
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

/// The value the rider means: the one of exactly this identifier, or else the one that the
/// agent itself calls by exactly this name, capitals aside. A value with more in brackets, such
/// as a long context that is billed by itself, is picked by its identifier only.
fn pick<'a>(
    offered: &[&'a SessionConfigSelectOption],
    wanted: &str,
) -> Option<&'a SessionConfigSelectOption> {
    let find = |holds: &dyn Fn(&SessionConfigSelectOption) -> bool| {
        offered.iter().copied().find(|option| holds(option))
    };
    find(&|option| &*option.value.0 == wanted).or_else(|| {
        find(&|option| option.name.eq_ignore_ascii_case(wanted) && !option.value.0.contains('['))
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

fn model(options: &[SessionConfigOption]) -> Option<(&SessionConfigOption, &SessionConfigSelect)> {
    option(options, &SessionConfigOptionCategory::Model, &["model"])
}

fn effort(options: &[SessionConfigOption]) -> Option<(&SessionConfigOption, &SessionConfigSelect)> {
    let category = SessionConfigOptionCategory::ThoughtLevel;
    option(options, &category, &["effort", "thought_level"])
}

fn choosable(found: Option<(&SessionConfigOption, &SessionConfigSelect)>) -> Vec<Choosable> {
    let values = found.map_or_else(Vec::new, |(_, select)| values(select));
    values
        .into_iter()
        .map(|option| Choosable {
            id: option.value.0.to_string(),
            name: option.name.clone(),
        })
        .collect()
}

/// What a value of the model is called: its name, or, of one that is only called the default,
/// the beginning of what is said of it.
fn called(option: &SessionConfigSelectOption) -> Option<String> {
    if !option.name.to_ascii_lowercase().starts_with("default") {
        return Some(option.name.clone());
    }
    let about = option.description.as_deref()?;
    let end = [" · ", ", ", ". ", "; ", " ("]
        .iter()
        .filter_map(|mark| about.find(mark))
        .min();
    let first = about[..end.unwrap_or(about.len())].trim();
    (!first.is_empty() && first.chars().count() <= 40).then(|| first.to_owned())
}

/// What the agent says it uses, which is the current value of its model.
fn in_use(select: &SessionConfigSelect) -> Option<String> {
    let current = values(select)
        .into_iter()
        .find(|option| option.value == select.current_value)?;
    called(current)
}

/// The line for a model that is not offered.
fn no_such_model(wanted: &str, options: &[SessionConfigOption]) -> String {
    let name = named(&COACH_MODEL, wanted);
    match model(options).and_then(|(_, select)| in_use(select)) {
        Some(used) => format!("This coach does not offer {name}; its default is used ({used})."),
        None => format!("This coach does not offer {name}; its default is used."),
    }
}

/// What the rider reads a value of a setting as: its label, without what explains it.
fn named<'a>(setting: &Setting<String>, value: &'a str) -> &'a str {
    let SettingKind::Choice { options, .. } = setting.spec.kind else {
        return value;
    };
    let found = options.iter().find(|option| option.value == value);
    found.map_or(value, |option| {
        option
            .label
            .split_once(':')
            .map_or(option.label, |(name, _)| name)
    })
}

fn set_option(
    session: &str,
    option: &SessionConfigOption,
    value: &SessionConfigSelectOption,
) -> SetSessionConfigOptionRequest {
    SetSessionConfigOptionRequest::new(session.to_owned(), option.id.clone(), value.value.clone())
}

/// Asks for the profile's mode, where the agent offers it. One that will not is left as it is:
/// what is not the app's is refused when leave is asked for it in any case. Which way Claude's
/// adapter takes, if either, is not verified.
async fn ask_mode(
    agent: &v1::ConnectionTo<Agent>,
    profile: &Profile,
    session: &str,
    offered: &mut Offered,
) -> Result<(), Trouble> {
    let Some(mode) = profile.mode.as_deref() else {
        return Ok(());
    };
    let category = SessionConfigOptionCategory::Mode;
    let answered = if let Some((found, select)) = option(&offered.options, &category, &["mode"]) {
        let value = values(select)
            .into_iter()
            .find(|option| &*option.value.0 == mode && option.value != select.current_value);
        let Some(value) = value else {
            return Ok(());
        };
        let request = set_option(session, found, value);
        let answer = agent.send_request(request).block_task().await;
        answer.map(|answer| offered.options = answer.config_options)
    } else {
        let wanted = offered.modes.as_ref().and_then(|modes| {
            let is_offered = modes.available_modes.iter().any(|one| &*one.id.0 == mode);
            (is_offered && &*modes.current_mode_id.0 != mode).then_some(())
        });
        if wanted.is_none() {
            return Ok(());
        }
        let request = SetSessionModeRequest::new(session.to_owned(), mode.to_owned());
        agent.send_request(request).block_task().await.map(|_| ())
    };
    if let Err(error) = answered
        && let trouble @ Trouble::Closed = Trouble::of(profile, &error)
    {
        return Err(trouble);
    }
    Ok(())
}

/// Sets what differs from what the session has, and says what it offers. A model that is
/// offered and cannot be set is an error; anything else that cannot be chosen is left alone, and
/// said if the rider chose it.
pub(super) async fn apply(
    agent: &v1::ConnectionTo<Agent>,
    profile: &Profile,
    session: &str,
    mut offered: Offered,
    choice: &Choice,
) -> Result<Offers, Trouble> {
    ask_mode(agent, profile, session, &mut offered).await?;
    let is_new = offered.is_new;
    let mut options = offered.options;
    let mut notes = Vec::new();
    let no_model = || Trouble::Failed(failure::of(profile, FailureKind::NoModel));
    let riders = Some(choice.riders.0.as_str()).filter(|model| !model.is_empty());
    let usual = profile.default_model.as_deref();
    // What "Default" stands for: the profile's, or else what the agent itself has in a new
    // session. One that was taken up may still have what was chosen for it before.
    let default = model(&options).and_then(|(_, select)| {
        let offered = values(select);
        let found = usual.and_then(|usual| pick(&offered, usual));
        let own = offered
            .iter()
            .copied()
            .find(|option| option.value == select.current_value);
        found.or_else(|| own.filter(|_| is_new))
    });
    let default_model = default.map(|option| option.value.0.to_string());
    let default_name = default.and_then(called);
    if let Some(wanted) = riders.or(usual) {
        let found = model(&options).and_then(|(found, select)| {
            let value = pick(&values(select), wanted)?;
            Some((value.value != select.current_value).then(|| set_option(session, found, value)))
        });
        match found {
            Some(Some(request)) => match agent.send_request(request).block_task().await {
                // The efforts on offer can depend on the model.
                Ok(answer) => options = answer.config_options,
                Err(error) => match Trouble::of(profile, &error) {
                    Trouble::Failed(failure)
                        if !matches!(
                            failure.kind,
                            FailureKind::NotLoggedIn | FailureKind::UsageLimit
                        ) =>
                    {
                        // One he has not chosen is nothing to refuse him an answer for.
                        if riders.is_some() {
                            return Err(no_model());
                        }
                        notes.push(no_such_model(wanted, &options));
                    }
                    trouble => return Err(trouble),
                },
            },
            Some(None) => {}
            None => notes.push(no_such_model(wanted, &options)),
        }
    }
    let chosen = choice.riders.1.as_str();
    let wanted = if chosen.is_empty() {
        profile.usual_effort.as_str()
    } else {
        chosen
    };
    if !wanted.is_empty() {
        let found = effort(&options).and_then(|(found, select)| {
            let value = pick(&values(select), wanted)?;
            Some((value.value != select.current_value).then(|| set_option(session, found, value)))
        });
        match found {
            Some(Some(request)) => {
                if let Err(error) = agent.send_request(request).block_task().await
                    && let trouble @ Trouble::Closed = Trouble::of(profile, &error)
                {
                    return Err(trouble);
                }
            }
            Some(None) => {}
            // The app's own usual one is nothing he has asked for.
            None if !chosen.is_empty() => notes.push(format!(
                "This coach does not offer the effort {}; its default is used.",
                named(&COACH_EFFORT, chosen)
            )),
            None => {}
        }
    }
    Ok(Offers {
        models: choosable(model(&options)),
        default_model,
        default_name,
        efforts: choosable(effort(&options)),
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(value: &str, name: &str) -> SessionConfigSelectOption {
        SessionConfigSelectOption::new(value.to_owned(), name)
    }

    #[test]
    fn a_choice_is_found_by_the_agent_s_own_names_and_never_by_likeness() {
        let offered = [
            option("default", "Default").description("Sonnet, for daily use".to_owned()),
            option("claude-opus-5", "Opus 5"),
            option("opus", "Opus"),
            option("haiku[1m]", "Haiku"),
            option("sonnet[1m]", "Sonnet (1M context)"),
            option("claude-fable-5", "Fable"),
        ];
        let offered: Vec<_> = offered.iter().collect();
        let picked = |wanted| pick(&offered, wanted).map(|option| option.value.0.to_string());
        assert_eq!(picked("opus").as_deref(), Some("opus"));
        assert_eq!(picked("claude-opus-5").as_deref(), Some("claude-opus-5"));
        assert_eq!(picked("fable").as_deref(), Some("claude-fable-5"));
        assert_eq!(picked("sonnet[1m]").as_deref(), Some("sonnet[1m]"));
        for not_offered in ["sonnet", "haiku", "op", "claude"] {
            assert_eq!(picked(not_offered), None, "{not_offered}");
        }
    }

    #[test]
    fn what_the_agent_uses_is_said_by_its_own_words() {
        let said = |name: &str, about: Option<&str>| {
            let current = option("now", name).description(about.map(str::to_owned));
            in_use(&SessionConfigSelect::new("now", vec![current]))
        };
        assert_eq!(said("Opus", Some("Most capable")).as_deref(), Some("Opus"));
        let about = "Opus 4.1 · Most capable";
        assert_eq!(
            said("Default (recommended)", Some(about)).as_deref(),
            Some("Opus 4.1")
        );
        assert_eq!(
            said("Default", Some("Sonnet, daily")).as_deref(),
            Some("Sonnet")
        );
        assert_eq!(said("Default", None), None);
        let long = "the model that fits the plan of the account that is signed in";
        assert_eq!(said("Default", Some(long)), None);
    }

    #[test]
    fn a_choice_is_named_as_the_settings_name_it() {
        assert_eq!(named(&COACH_MODEL, "haiku"), "Haiku");
        assert_eq!(named(&COACH_MODEL, "sonnet"), "Sonnet");
        assert_eq!(named(&COACH_EFFORT, "xhigh"), "Very high");
        assert_eq!(named(&COACH_EFFORT, "fake:unknown"), "fake:unknown");
    }
}
