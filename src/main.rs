mod api;
mod config;
mod markdown;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use clap::{Args, Parser, Subcommand, ValueEnum};
use serde_json::{Value, json};

/// Manage Sentry issues from the command line.
#[derive(Parser)]
#[command(name = "sentry", version, about)]
struct Cli {
    /// Sentry auth token
    #[arg(long, env = "SENTRY_AUTH_TOKEN", hide_env_values = true, global = true)]
    auth_token: Option<String>,

    /// Organization slug
    #[arg(long, short, env = "SENTRY_ORG", global = true)]
    org: Option<String>,

    /// Project slug (limits `list` to one project)
    #[arg(long, short, env = "SENTRY_PROJECT", global = true)]
    project: Option<String>,

    /// Base URL of the Sentry instance [default: https://sentry.io]
    #[arg(long, env = "SENTRY_URL", global = true)]
    url: Option<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List issues (unresolved by default)
    #[command(visible_alias = "ls")]
    List(ListArgs),
    /// Mark one or more issues as resolved
    Resolve {
        /// Issue short IDs (e.g. RUST-12) or numeric IDs
        #[arg(required = true)]
        issues: Vec<String>,
        /// Resolve in the next release instead of immediately
        #[arg(long)]
        in_next_release: bool,
    },
    /// Reopen one or more resolved issues
    Unresolve {
        /// Issue short IDs (e.g. RUST-12) or numeric IDs
        #[arg(required = true)]
        issues: Vec<String>,
    },
    /// Print markdown context for an issue (details, stack trace, breadcrumbs, tags)
    Context {
        /// Issue short ID (e.g. RUST-12) or numeric ID
        issue: String,
        /// Maximum stack frames to show per exception
        #[arg(long, default_value_t = 50)]
        max_frames: usize,
        /// Print the raw issue and latest event as JSON instead
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args)]
struct ListArgs {
    /// Sentry search query
    #[arg(default_value = "is:unresolved")]
    query: String,
    /// Maximum number of issues to show (Sentry caps this at 100)
    #[arg(long, short = 'n', default_value_t = 25)]
    limit: u32,
    /// Sort order
    #[arg(long, short, value_enum, default_value_t = Sort::Date)]
    sort: Sort,
    /// Only issues seen within this period (e.g. 24h, 14d)
    #[arg(long, default_value = "90d")]
    period: String,
    /// Only issues from this environment
    #[arg(long, short)]
    environment: Option<String>,
    /// Print raw JSON
    #[arg(long)]
    json: bool,
}

#[derive(Clone, Copy, ValueEnum)]
enum Sort {
    /// Last seen
    Date,
    /// First seen
    New,
    /// Number of events
    Freq,
    /// Number of users affected
    User,
}

impl Sort {
    fn as_str(self) -> &'static str {
        match self {
            Sort::Date => "date",
            Sort::New => "new",
            Sort::Freq => "freq",
            Sort::User => "user",
        }
    }
}

fn main() -> Result<()> {
    let _ = dotenvy::dotenv();
    let cli = Cli::parse();

    // Flags and environment variables win; the config file fills the gaps.
    // Empty values (e.g. `SENTRY_PROJECT=`) count as unset.
    let config = config::load()?;
    let pick = |cli: Option<String>, file: Option<String>| {
        cli.filter(|v| !v.is_empty())
            .or(file.filter(|v| !v.is_empty()))
    };
    let config_hint = config::path()
        .map(|p| format!(", or add it to {}", p.display()))
        .unwrap_or_default();

    let token = pick(cli.auth_token, config.auth_token).with_context(|| {
        format!("no auth token: set SENTRY_AUTH_TOKEN, pass --auth-token{config_hint}")
    })?;
    let org = pick(cli.org, config.org)
        .with_context(|| format!("no organization: set SENTRY_ORG, pass --org{config_hint}"))?;
    let project = pick(cli.project, config.project);
    let url = pick(cli.url, config.url).unwrap_or_else(|| "https://sentry.io".to_string());
    let client = api::Client::new(&url, org, &token)?;

    match cli.command {
        Command::List(args) => list(&client, project.as_deref(), args),
        Command::Resolve {
            issues,
            in_next_release,
        } => {
            let mut body = json!({ "status": "resolved" });
            if in_next_release {
                body["statusDetails"] = json!({ "inNextRelease": true });
            }
            set_status(&client, &issues, body, "Resolved")
        }
        Command::Unresolve { issues } => set_status(
            &client,
            &issues,
            json!({ "status": "unresolved" }),
            "Unresolved",
        ),
        Command::Context {
            issue,
            max_frames,
            json,
        } => context(&client, &issue, max_frames, json),
    }
}

fn list(client: &api::Client, project: Option<&str>, args: ListArgs) -> Result<()> {
    let mut query = vec![
        ("query", args.query),
        ("limit", args.limit.min(100).to_string()),
        ("sort", args.sort.as_str().to_string()),
        ("statsPeriod", args.period),
    ];
    if let Some(env) = args.environment {
        query.push(("environment", env));
    }
    let issues = client.list_issues(query, project)?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&issues)?);
        return Ok(());
    }
    let issues = issues.as_array().context("expected a list of issues")?;
    if issues.is_empty() {
        eprintln!("No issues found.");
        return Ok(());
    }

    let now = Utc::now();
    let rows: Vec<[String; 6]> = issues
        .iter()
        .map(|i| {
            let str_of = |k: &str| match &i[k] {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                v => v.to_string(),
            };
            [
                str_of("shortId"),
                str_of("level"),
                str_of("count"),
                str_of("userCount"),
                i["lastSeen"]
                    .as_str()
                    .map(|t| ago(t, now))
                    .unwrap_or_default(),
                markdown::truncate(&str_of("title").replace('\n', " "), 90),
            ]
        })
        .collect();

    let header = ["ID", "LEVEL", "EVENTS", "USERS", "LAST SEEN", "TITLE"];
    let mut widths = header.map(|h| h.len());
    for row in &rows {
        for (w, cell) in widths.iter_mut().zip(row) {
            *w = (*w).max(cell.chars().count());
        }
    }
    let print_row = |cells: [&str; 6]| {
        let mut line = String::new();
        for (i, cell) in cells.iter().enumerate() {
            if i == 5 {
                line.push_str(cell); // last column: no padding
            } else {
                line.push_str(&format!("{:<w$}  ", cell, w = widths[i]));
            }
        }
        println!("{}", line.trim_end());
    };
    print_row(header);
    for row in &rows {
        print_row(std::array::from_fn(|i| row[i].as_str()));
    }
    Ok(())
}

fn set_status(client: &api::Client, issues: &[String], body: Value, verb: &str) -> Result<()> {
    let mut failed = 0;
    for issue in issues {
        let result = client
            .issue_id(issue)
            .and_then(|id| client.update_issue(&id, body.clone()));
        match result {
            Ok(updated) => {
                let id = updated["shortId"].as_str().unwrap_or(issue);
                let title = updated["title"].as_str().unwrap_or("");
                println!("{verb} {id}: {title}");
            }
            Err(e) => {
                failed += 1;
                eprintln!("error: {issue}: {e:#}");
            }
        }
    }
    if failed > 0 {
        bail!("{failed} of {} issues failed", issues.len());
    }
    Ok(())
}

fn context(client: &api::Client, issue: &str, max_frames: usize, as_json: bool) -> Result<()> {
    let id = client.issue_id(issue)?;
    let issue = client.issue(&id)?;
    // An issue can exist without retrievable events (e.g. past retention).
    let event = match client.latest_event(&id) {
        Ok(e) => Some(e),
        Err(e) => {
            eprintln!("warning: could not load latest event: {e:#}");
            None
        }
    };
    if as_json {
        let out = json!({ "issue": issue, "event": event });
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        print!("{}", markdown::render(&issue, event.as_ref(), max_frames));
    }
    Ok(())
}

/// "3h ago"-style relative time from an RFC 3339 timestamp.
fn ago(timestamp: &str, now: DateTime<Utc>) -> String {
    let Ok(t) = DateTime::parse_from_rfc3339(timestamp) else {
        return timestamp.to_string();
    };
    let secs = (now - t.with_timezone(&Utc)).num_seconds().max(0);
    match secs {
        0..60 => format!("{secs}s ago"),
        60..3600 => format!("{}m ago", secs / 60),
        3600..86400 => format!("{}h ago", secs / 3600),
        _ => format!("{}d ago", secs / 86400),
    }
}
