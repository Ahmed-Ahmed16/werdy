//! Create cohorts and appoint their mentors (decision 0053, ticket #242).
//!
//! The owner runs this by hand about once a year, with the database
//! connection string in `SUPABASE_DB_URL` and `psql` installed. The planning
//! and parsing below are pure and tested. Names and emails reach SQL only as
//! psql variables (`:'name'`), never pasted into the SQL text. The mentor
//! limit is read from the `cohort_watcher_limit` setting, not written here.

use std::io::Write;
use std::process::{Command, Stdio};

use serde_json::Value;

/// What the database says about cohorts, from `werdy_private.cohort_list()`.
#[derive(Debug, PartialEq, Eq)]
pub struct Listing {
    pub limit: usize,
    pub cohorts: Vec<CohortInfo>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct CohortInfo {
    pub name: String,
    pub mentors: Vec<String>,
    pub students: u64,
}

/// One SQL statement and its psql variables.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub sql: &'static str,
    pub vars: Vec<(&'static str, String)>,
}

pub const LIST_SQL: &str = "select werdy_private.cohort_list();";

pub fn parse_name(text: &str) -> Result<String, String> {
    let name = text.trim();
    let length = name.chars().count();
    if length == 0 || length > 80 {
        return Err("a cohort name is 1 to 80 characters".to_string());
    }
    if name.chars().any(char::is_control) {
        return Err("a cohort name has no control characters".to_string());
    }
    Ok(name.to_string())
}

/// A Google email, lowercased. Rejects empty, spaces, a missing or second `@`,
/// an empty side, and anything over 254 characters.
pub fn parse_email(text: &str) -> Result<String, String> {
    let email = text.trim().to_lowercase();
    let bad = || format!("`{}` is not an email address", text.trim());
    if email.len() > 254 || email.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(bad());
    }
    match email.split_once('@') {
        Some((user, host)) if !user.is_empty() && host.contains('.') && !host.contains('@') => {
            if host.starts_with('.') || host.ends_with('.') {
                return Err(bad());
            }
            Ok(email)
        }
        _ => Err(bad()),
    }
}

pub fn parse_listing(json: &str) -> Result<Listing, String> {
    let value: Value =
        serde_json::from_str(json.trim()).map_err(|_| "the database reply is not JSON")?;
    let limit = value
        .get("limit")
        .and_then(Value::as_u64)
        .ok_or("the database reply has no watcher limit setting")?;
    let limit = usize::try_from(limit).map_err(|_| "the watcher limit is too large")?;
    let mut cohorts = Vec::new();
    for entry in value
        .get("cohorts")
        .and_then(Value::as_array)
        .ok_or("the database reply has no cohorts list")?
    {
        let name = entry
            .get("name")
            .and_then(Value::as_str)
            .ok_or("a cohort has no name")?
            .to_string();
        let mentors = entry
            .get("mentors")
            .and_then(Value::as_array)
            .ok_or("a cohort has no mentors list")?
            .iter()
            .map(|m| m.as_str().map(str::to_string).ok_or("a mentor is not text"))
            .collect::<Result<Vec<_>, _>>()?;
        let students = entry.get("students").and_then(Value::as_u64).unwrap_or(0);
        cohorts.push(CohortInfo {
            name,
            mentors,
            students,
        });
    }
    Ok(Listing { limit, cohorts })
}

/// Stable output: cohorts by name, one block each.
pub fn format_listing(listing: &Listing) -> String {
    if listing.cohorts.is_empty() {
        return "No cohorts yet.\n".to_string();
    }
    let mut cohorts: Vec<&CohortInfo> = listing.cohorts.iter().collect();
    cohorts.sort_by_key(|c| c.name.to_lowercase());
    let mut out = String::new();
    for cohort in cohorts {
        out.push_str(&format!(
            "{}: {} students, mentors {}/{}\n",
            cohort.name,
            cohort.students,
            cohort.mentors.len(),
            listing.limit
        ));
        for mentor in &cohort.mentors {
            out.push_str(&format!("  {mentor}\n"));
        }
    }
    out
}

fn find<'a>(listing: &'a Listing, name: &str) -> Result<&'a CohortInfo, String> {
    listing
        .cohorts
        .iter()
        .find(|c| c.name.to_lowercase() == name.to_lowercase())
        .ok_or_else(|| format!("no cohort named `{name}`. Run `cargo xtask cohort list`."))
}

pub fn plan_create(listing: &Listing, name: &str) -> Result<Plan, String> {
    let name = parse_name(name)?;
    if find(listing, &name).is_ok() {
        return Err(format!("a cohort named `{name}` already exists"));
    }
    Ok(Plan {
        sql: "select werdy_private.cohort_create(:'name');",
        vars: vec![("name", name)],
    })
}

/// `None` means the person is already a mentor, so there is nothing to do.
pub fn plan_add_mentor(
    listing: &Listing,
    cohort: &str,
    email: &str,
) -> Result<Option<Plan>, String> {
    let name = parse_name(cohort)?;
    let email = parse_email(email)?;
    let info = find(listing, &name)?;
    if info.mentors.iter().any(|m| m.to_lowercase() == email) {
        return Ok(None);
    }
    if info.mentors.len() >= listing.limit {
        return Err(format!(
            "`{}` already has {} mentors, the limit in the cohort_watcher_limit setting",
            info.name, listing.limit
        ));
    }
    Ok(Some(Plan {
        sql: "select werdy_private.cohort_appoint(:'name', :'email');",
        vars: vec![("name", info.name.clone()), ("email", email)],
    }))
}

pub fn plan_remove_mentor(listing: &Listing, cohort: &str, email: &str) -> Result<Plan, String> {
    let name = parse_name(cohort)?;
    let email = parse_email(email)?;
    let info = find(listing, &name)?;
    if !info.mentors.iter().any(|m| m.to_lowercase() == email) {
        return Err(format!("{email} is not a mentor of `{}`", info.name));
    }
    Ok(Plan {
        sql: "select werdy_private.cohort_dismiss(:'name', :'email');",
        vars: vec![("name", info.name.clone()), ("email", email)],
    })
}

const INVALID_CONNECTION: &str = "set SUPABASE_DB_URL to a valid PostgreSQL URL";

fn decode_url_field(field: &str) -> Result<String, String> {
    let decoded = percent_encoding::percent_decode_str(field)
        .decode_utf8()
        .map_err(|_| INVALID_CONNECTION)?;
    if decoded.contains('\0') {
        return Err(INVALID_CONNECTION.into());
    }
    Ok(decoded.into_owned())
}

fn password_from_url_query(connection: &mut url::Url) -> Result<Option<String>, String> {
    let Some(query) = connection.query() else {
        return Ok(None);
    };
    let mut password = None;
    let mut retained = Vec::new();
    for pair in query.split('&') {
        let (key, encoded) = pair.split_once('=').ok_or(INVALID_CONNECTION)?;
        match decode_url_field(key)?.as_str() {
            "password" => password = Some(decode_url_field(encoded)?),
            "sslpassword" => {
                return Err("keep certificate passwords out of SUPABASE_DB_URL".into());
            }
            _ => retained.push(pair),
        }
    }
    let retained = retained.join("&");
    connection.set_query((!retained.is_empty()).then_some(retained.as_str()));
    Ok(password)
}

fn psql_command(raw_url: &str) -> Result<Command, String> {
    let mut connection = url::Url::parse(raw_url).map_err(|_| INVALID_CONNECTION)?;
    if !matches!(connection.scheme(), "postgres" | "postgresql") || connection.fragment().is_some()
    {
        return Err(INVALID_CONNECTION.into());
    }
    let inline_password = connection.password().map(decode_url_field).transpose()?;
    if inline_password.is_some() {
        connection
            .set_password(None)
            .map_err(|_| INVALID_CONNECTION)?;
    }
    // libpq reads query parameters after the URI authority.
    let password = password_from_url_query(&mut connection)?.or(inline_password);

    let mut command = Command::new("psql");
    command
        .args([
            "-X",
            "-w",
            "-d",
            connection.as_str(),
            "-v",
            "ON_ERROR_STOP=1",
            "-A",
            "-t",
            "-q",
        ])
        .env_remove("SUPABASE_DB_URL");
    if let Some(password) = password {
        command.env("PGPASSWORD", password);
    }
    Ok(command)
}

fn psql_output(exit_code: Option<i32>, stdout: Vec<u8>) -> Result<String, String> {
    match exit_code {
        Some(0) => {
            String::from_utf8(stdout).map_err(|_| "psql returned output that is not UTF-8".into())
        }
        Some(2) => Err("psql could not connect. Check SUPABASE_DB_URL and credentials.".into()),
        Some(3) => Err("the database refused the cohort statement".into()),
        _ => Err("psql failed. Check SUPABASE_DB_URL and credentials.".into()),
    }
}

/// Use stdin so psql substitutes names and emails as SQL literal variables.
fn psql(sql: &str, vars: &[(&str, String)]) -> Result<String, String> {
    let url = std::env::var("SUPABASE_DB_URL").map_err(|_| INVALID_CONNECTION)?;
    let mut command = psql_command(&url)?;
    for (key, value) in vars {
        command.arg("-v").arg(format!("{key}={value}"));
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // libpq can include fragments of connection credentials in diagnostics.
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "cannot run psql. Check that it is installed and on PATH.")?;
    let written = child
        .stdin
        .take()
        .ok_or("cannot open psql input")
        .and_then(|mut stdin| {
            stdin
                .write_all(sql.as_bytes())
                .map_err(|_| "cannot write to psql")
        });
    let output = child
        .wait_with_output()
        .map_err(|_| "cannot read the psql result")?;
    let answer = psql_output(output.status.code(), output.stdout)?;
    written?;
    Ok(answer)
}

fn current() -> Result<Listing, String> {
    parse_listing(&psql(LIST_SQL, &[])?)
}

fn apply(plan: &Plan) -> Result<(), String> {
    psql(plan.sql, &plan.vars).map(|_| ())
}

pub fn list() -> Result<(), String> {
    print!("{}", format_listing(&current()?));
    Ok(())
}

pub fn create(name: &str) -> Result<(), String> {
    let plan = plan_create(&current()?, name)?;
    apply(&plan)?;
    println!("Created cohort `{}`.", plan.vars[0].1);
    Ok(())
}

pub fn add_mentor(cohort: &str, email: &str) -> Result<(), String> {
    match plan_add_mentor(&current()?, cohort, email)? {
        Some(plan) => {
            apply(&plan)?;
            println!(
                "{} is now a mentor of `{}`.",
                plan.vars[1].1, plan.vars[0].1
            );
        }
        None => println!("Already a mentor. Nothing changed."),
    }
    Ok(())
}

pub fn remove_mentor(cohort: &str, email: &str) -> Result<(), String> {
    let plan = plan_remove_mentor(&current()?, cohort, email)?;
    apply(&plan)?;
    println!(
        "{} is no longer a mentor of `{}`. Students keep what the mentor added.",
        plan.vars[1].1, plan.vars[0].1
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psql_receives_the_password_outside_argv_and_keeps_connection_options() {
        for (input, expected_password) in [
            (
                "postgresql://mentor:fixture%2Bpass%40@db.example.test/werdy?sslmode=require",
                Some("fixture+pass@"),
            ),
            (
                "postgres://mentor:unused@db.example.test/werdy?%70assword=fixture%2Bpass%40&sslmode=require",
                Some("fixture+pass@"),
            ),
            (
                "postgresql://mentor@db.example.test/werdy?sslmode=require",
                None,
            ),
        ] {
            let command = psql_command(input).unwrap();
            let args: Vec<_> = command.get_args().collect();
            let database = args.iter().position(|argument| *argument == "-d").unwrap();
            let expected_uri = input.split_once("://").unwrap().0.to_owned()
                + "://mentor@db.example.test/werdy?sslmode=require";
            assert_eq!(args[database + 1], std::ffi::OsStr::new(&expected_uri));
            let password = command
                .get_envs()
                .find(|(key, _)| *key == "PGPASSWORD")
                .and_then(|(_, value)| value);
            assert_eq!(password, expected_password.map(std::ffi::OsStr::new));
            assert!(
                command
                    .get_envs()
                    .any(|(key, value)| key == "SUPABASE_DB_URL" && value.is_none())
            );
        }
    }

    #[test]
    fn a_password_that_cannot_be_passed_safely_refuses_the_url() {
        for url in [
            "postgresql://mentor:fixture%00pass@db.example.test/werdy",
            "postgresql://mentor@db.example.test/werdy?sslpassword=fixture",
        ] {
            assert!(psql_command(url).is_err());
        }
    }

    #[test]
    fn psql_failures_report_the_step_without_process_output() {
        let connection = psql_output(Some(2), b"untrusted output".to_vec());
        assert_eq!(
            connection,
            Err("psql could not connect. Check SUPABASE_DB_URL and credentials.".into())
        );
        let statement = psql_output(Some(3), b"untrusted output".to_vec());
        assert_eq!(
            statement,
            Err("the database refused the cohort statement".into())
        );
    }

    const REPLY: &str = r#"{"limit":3,"cohorts":[
        {"name":"Cohort 2","mentors":["a@x.test"],"students":4},
        {"name":"Cohort 1","mentors":["a@x.test","b@x.test","c@x.test"],"students":12}]}"#;

    fn listing() -> Listing {
        parse_listing(REPLY).unwrap()
    }

    #[test]
    fn a_name_and_an_email_become_the_right_request() {
        let plan = plan_add_mentor(&listing(), " cohort 2 ", " New@X.Test ")
            .unwrap()
            .unwrap();
        assert_eq!(
            plan.sql,
            "select werdy_private.cohort_appoint(:'name', :'email');"
        );
        assert_eq!(
            plan.vars,
            vec![
                ("name", "Cohort 2".to_string()),
                ("email", "new@x.test".to_string())
            ]
        );
        let plan = plan_create(&listing(), "  Cohort 3 ").unwrap();
        assert_eq!(plan.vars, vec![("name", "Cohort 3".to_string())]);
    }

    #[test]
    fn a_fourth_mentor_is_refused_using_the_setting() {
        let error = plan_add_mentor(&listing(), "Cohort 1", "d@x.test").unwrap_err();
        assert!(error.contains("3 mentors"));
        let mut five = listing();
        five.limit = 5;
        assert!(plan_add_mentor(&five, "Cohort 1", "d@x.test").is_ok());
    }

    #[test]
    fn an_existing_mentor_is_not_added_twice() {
        assert_eq!(
            plan_add_mentor(&listing(), "Cohort 1", "A@x.test"),
            Ok(None)
        );
    }

    #[test]
    fn bad_emails_are_errors_not_panics() {
        for bad in [
            "",
            "   ",
            "a",
            "@x.test",
            "a@",
            "a@x",
            "a b@x.test",
            "a@@x.test",
            "a@x.test.",
            "a@.test",
            "a@x@y.test",
        ] {
            assert!(parse_email(bad).is_err(), "{bad:?}");
        }
        assert!(parse_email(&format!("{}@x.test", "a".repeat(260))).is_err());
        assert_eq!(parse_email(" Me@Gmail.com ").unwrap(), "me@gmail.com");
    }

    #[test]
    fn bad_names_unknown_cohorts_and_duplicates_are_errors() {
        assert!(parse_name("").is_err());
        assert!(parse_name(&"x".repeat(81)).is_err());
        assert!(parse_name("a\nb").is_err());
        assert!(plan_add_mentor(&listing(), "Cohort 9", "d@x.test").is_err());
        assert!(plan_create(&listing(), "cohort 1").is_err());
        assert!(plan_remove_mentor(&listing(), "Cohort 2", "zzz@x.test").is_err());
        assert!(plan_remove_mentor(&listing(), "Cohort 2", "a@x.test").is_ok());
    }

    #[test]
    fn sql_text_never_holds_user_input() {
        let plan = plan_create(&listing(), "x'); drop table users; --").unwrap();
        assert!(!plan.sql.contains("drop"));
        assert_eq!(plan.vars[0].1, "x'); drop table users; --");
    }

    #[test]
    fn list_output_is_stable_and_sorted() {
        assert_eq!(
            format_listing(&listing()),
            "Cohort 1: 12 students, mentors 3/3\n  a@x.test\n  b@x.test\n  c@x.test\n\
             Cohort 2: 4 students, mentors 1/3\n  a@x.test\n"
        );
        let empty = parse_listing(r#"{"limit":3,"cohorts":[]}"#).unwrap();
        assert_eq!(format_listing(&empty), "No cohorts yet.\n");
    }

    #[test]
    fn a_bad_reply_is_an_error() {
        assert!(parse_listing("").is_err());
        assert!(parse_listing(r#"{"cohorts":[]}"#).is_err());
        assert!(parse_listing(r#"{"limit":3}"#).is_err());
        assert!(parse_listing(r#"{"limit":3,"cohorts":[{"mentors":[]}]}"#).is_err());
    }
}
