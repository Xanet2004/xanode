//! Structured personal facts use a stable text representation compatible with existing memory archives.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Subject {
    User,
    Assistant,
}

impl Subject {
    pub fn label(&self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonalFact {
    pub subject: Subject,
    pub key: String,
    pub value: String,
}

pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}
pub fn alias(word: &str) -> &str {
    match word {
        "nombre" | "llamo" | "llamas" => "name",
        "edad" | "años" | "old" => "age",
        "ciudad" | "city" => "city",
        "país" | "pais" => "country",
        "profesión" | "profesion" | "occupation" => "occupation",
        "preferencia" | "preferencias" | "preferences" => "preference",
        _ => word,
    }
}
fn key(text: &str) -> String {
    words(text)
        .iter()
        .map(|w| alias(w))
        .collect::<Vec<_>>()
        .join("_")
}
impl PersonalFact {
    pub fn normalized(mut self) -> Option<Self> {
        self.key = key(&self.key);
        self.value = self.value.trim().to_owned();
        if self.key.is_empty()
            || self.key.len() > 100
            || self.value.is_empty()
            || self.value.len() > 1800
            || self.value.contains(['\n', '\r', '\0'])
        {
            return None;
        }
        Some(self)
    }
    pub fn encoded(&self) -> String {
        format!("{}.{} = {}", self.subject.label(), self.key, self.value)
    }
    pub fn identity(&self) -> String {
        format!(
            "{}.{} = {}",
            self.subject.label(),
            self.key,
            self.value
                .trim_end_matches('.')
                .split_whitespace()
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
                .join(" ")
        )
    }
    pub fn evidence(&self) -> String {
        format!(
            "{}'s {}: {}",
            self.subject.label(),
            self.key.replace('_', " "),
            self.value
        )
    }
}

fn structured(text: &str) -> Option<PersonalFact> {
    let (path, value) = text.split_once(" = ")?;
    let (subject, key) = path.split_once('.')?;
    let subject = match subject {
        "user" => Subject::User,
        "assistant" => Subject::Assistant,
        _ => return None,
    };
    PersonalFact {
        subject,
        key: key.into(),
        value: value.into(),
    }
    .normalized()
}

/// A first-person memory from an owner-controlled personal scope describes the user.
/// Do not reinterpret first person in stories or arbitrary project notes.
pub fn parse(text: &str, scope: &str) -> Option<PersonalFact> {
    if let Some(fact) = structured(text) {
        return Some(fact);
    }
    if !matches!(scope, "personal-assistant" | "global-user") {
        return None;
    }
    let text = text.trim();
    let lower = text.to_lowercase();
    if lower.len() != text.len() {
        return None;
    }
    for (prefix, subject) in [
        ("my ", Subject::User),
        ("the user's ", Subject::User),
        ("user's ", Subject::User),
        ("mi ", Subject::User),
        ("assistant's ", Subject::Assistant),
        ("the assistant's ", Subject::Assistant),
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            for delimiter in [" is ", " are ", " es ", " son "] {
                if let Some(split) = rest.find(delimiter) {
                    return PersonalFact {
                        subject: subject.clone(),
                        key: rest[..split].into(),
                        value: text[prefix.len() + split + delimiter.len()..].into(),
                    }
                    .normalized();
                }
            }
        }
    }
    for prefix in ["me llamo ", "i am called ", "i'm called "] {
        if lower.starts_with(prefix) {
            return PersonalFact {
                subject: Subject::User,
                key: "name".into(),
                value: text[prefix.len()..].into(),
            }
            .normalized();
        }
    }
    for prefix in [
        "user has ",
        "the user has ",
        "user is ",
        "the user is ",
        "i am ",
        "i'm ",
        "tengo ",
        "usuario tiene ",
        "el usuario tiene ",
    ] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            let tokens = words(rest);
            if tokens
                .first()
                .and_then(|w| w.parse::<u8>().ok())
                .is_some_and(|age| age <= 130)
                && tokens
                    .get(1)
                    .is_some_and(|w| matches!(w.as_str(), "year" | "years" | "años"))
                && tokens.get(2).is_none_or(|w| w == "old")
            {
                return Some(PersonalFact {
                    subject: Subject::User,
                    key: "age".into(),
                    value: tokens[0].clone(),
                });
            }
        }
    }
    None
}

pub fn question_subject(query: &str) -> Option<Subject> {
    let tokens = words(query);
    let question = query.contains('?')
        || tokens.iter().any(|w| {
            matches!(
                w.as_str(),
                "what"
                    | "which"
                    | "how"
                    | "where"
                    | "when"
                    | "who"
                    | "why"
                    | "do"
                    | "does"
                    | "tell"
                    | "qué"
                    | "que"
                    | "cuál"
                    | "cual"
                    | "cómo"
                    | "como"
                    | "cuánto"
                    | "cuántos"
                    | "cuantos"
                    | "cuanta"
                    | "cuantas"
                    | "dónde"
                    | "donde"
                    | "quién"
                    | "quien"
                    | "dime"
            )
        });
    if !question {
        return None;
    }
    subject_for(query)
}
pub fn subject_for(query: &str) -> Option<Subject> {
    let tokens = words(query);
    if tokens.iter().any(|w| {
        matches!(
            w.as_str(),
            "i" | "my"
                | "me"
                | "mine"
                | "myself"
                | "mi"
                | "mis"
                | "mí"
                | "yo"
                | "tengo"
                | "soy"
                | "llamo"
                | "vivo"
                | "resido"
                | "estudio"
                | "trabajo"
                | "prefiero"
                | "usuario"
                | "user"
        )
    }) {
        return Some(Subject::User);
    }
    if tokens.iter().any(|w| {
        matches!(
            w.as_str(),
            "your" | "tu" | "tus" | "assistant" | "asistente" | "llamas"
        )
    }) {
        return Some(Subject::Assistant);
    }
    None
}

pub fn query_key(query: &str) -> Option<&'static str> {
    subject_for(query)?;
    let tokens = words(query);
    let grammar = [
        "what",
        "which",
        "how",
        "where",
        "when",
        "who",
        "why",
        "do",
        "does",
        "did",
        "can",
        "could",
        "you",
        "know",
        "tell",
        "remember",
        "recall",
        "is",
        "are",
        "am",
        "was",
        "were",
        "has",
        "have",
        "i",
        "my",
        "me",
        "mine",
        "myself",
        "your",
        "the",
        "of",
        "user",
        "assistant",
        "s",
        "qué",
        "que",
        "cuál",
        "cual",
        "cómo",
        "como",
        "cuánto",
        "cuántos",
        "cuantos",
        "cuanta",
        "cuantas",
        "dónde",
        "donde",
        "quién",
        "quien",
        "dime",
        "sabes",
        "sabe",
        "recuerdas",
        "recuerda",
        "es",
        "soy",
        "tengo",
        "tiene",
        "mi",
        "mis",
        "mí",
        "me",
        "yo",
        "tu",
        "tus",
        "usuario",
        "asistente",
        "el",
        "la",
        "de",
        "se",
        "mi",
        "mis",
        "te",
        "años",
        "year",
        "years",
        "old",
    ];
    for (canonical, aliases) in [
        ("name", &["name", "nombre", "llamo", "llamas"][..]),
        ("age", &["age", "edad", "old", "años"][..]),
        ("city", &["city", "ciudad"][..]),
        ("country", &["country", "país", "pais"][..]),
        ("occupation", &["occupation", "profesión", "profesion"][..]),
    ] {
        if tokens.iter().any(|word| aliases.contains(&word.as_str()))
            && tokens
                .iter()
                .all(|word| aliases.contains(&word.as_str()) || grammar.contains(&word.as_str()))
        {
            return Some(canonical);
        }
    }
    None
}
