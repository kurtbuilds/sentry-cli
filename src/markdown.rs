//! Render an issue + its latest event as markdown, similar to the
//! "Copy as Markdown" view in the Sentry web UI.

use serde_json::Value;
use std::fmt::Write;

fn s<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// Display a scalar JSON value without quotes; compound values as compact JSON.
fn scalar(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn lang(platform: Option<&str>) -> &str {
    match platform.unwrap_or("") {
        "native" | "other" | "" => "",
        "node" => "javascript",
        "cocoa" => "swift",
        p => p,
    }
}

pub fn render(issue: &Value, event: Option<&Value>, max_frames: usize) -> String {
    let mut o = String::new();
    let title = s(issue, "title").unwrap_or("(untitled)");
    match s(issue, "shortId") {
        Some(id) => writeln!(o, "# {id}: {title}").unwrap(),
        None => writeln!(o, "# {title}").unwrap(),
    }
    o.push('\n');

    let mut field = |label: &str, value: Option<String>| {
        if let Some(v) = value.filter(|v| !v.is_empty()) {
            writeln!(o, "- **{label}**: {v}").unwrap();
        }
    };
    field("Link", s(issue, "permalink").map(Into::into));
    field("Project", s(&issue["project"], "slug").map(Into::into));
    let status = match (s(issue, "status"), s(issue, "substatus")) {
        (Some(a), Some(b)) => Some(format!("{a} ({b})")),
        (a, _) => a.map(Into::into),
    };
    field("Status", status);
    field("Level", s(issue, "level").map(Into::into));
    field("Priority", s(issue, "priority").map(Into::into));
    field("Platform", s(issue, "platform").map(Into::into));
    field("Culprit", s(issue, "culprit").map(|c| format!("`{c}`")));
    field("Events", issue.get("count").map(scalar));
    field("Users affected", issue.get("userCount").map(scalar));
    field("First seen", s(issue, "firstSeen").map(Into::into));
    field("Last seen", s(issue, "lastSeen").map(Into::into));
    field(
        "Assigned to",
        s(&issue["assignedTo"], "name").map(Into::into),
    );
    if issue["isUnhandled"].as_bool() == Some(true) {
        field("Handled", Some("no".into()));
    }

    let Some(event) = event else {
        o.push_str("\n_No event data available._\n");
        return o;
    };

    field("Event ID", s(event, "eventID").map(Into::into));
    field("Event time", s(event, "dateCreated").map(Into::into));
    field("Release", s(&event["release"], "version").map(Into::into));

    let platform = s(event, "platform").or(s(issue, "platform"));
    let entries = event["entries"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let entry = |ty: &str| entries.iter().find(|e| e["type"] == ty).map(|e| &e["data"]);

    if let Some(msg) = entry("message").and_then(|m| s(m, "formatted")) {
        write!(o, "\n## Message\n\n```\n{msg}\n```\n").unwrap();
    }

    if let Some(values) = entry("exception").and_then(|e| e["values"].as_array()) {
        // The API lists chained exceptions oldest-first; show the outermost first.
        for (i, exc) in values.iter().rev().enumerate() {
            let ty = s(exc, "type").unwrap_or("Exception");
            let heading = if i == 0 { "Exception" } else { "Caused by" };
            write!(o, "\n## {heading}: {ty}\n\n").unwrap();
            if let Some(v) = s(exc, "value") {
                write!(o, "```\n{v}\n```\n\n").unwrap();
            }
            if let Some(mech) = exc.get("mechanism").filter(|m| m.is_object()) {
                let handled = match mech["handled"].as_bool() {
                    Some(true) => ", handled",
                    Some(false) => ", unhandled",
                    None => "",
                };
                if let Some(t) = s(mech, "type") {
                    write!(o, "Mechanism: `{t}`{handled}\n\n").unwrap();
                }
            }
            if let Some(frames) = exc["stacktrace"]["frames"].as_array() {
                stacktrace(&mut o, frames, platform, max_frames);
            }
        }
    }

    if let Some(req) = entry("request") {
        o.push_str("\n## Request\n\n");
        let method = s(req, "method").unwrap_or("");
        let url = s(req, "url").unwrap_or("");
        writeln!(o, "`{method} {url}`").unwrap();
        if let Some(q) = req["query"].as_array().filter(|q| !q.is_empty()) {
            o.push_str("\nQuery:\n");
            for pair in q {
                writeln!(o, "- `{}` = `{}`", scalar(&pair[0]), scalar(&pair[1])).unwrap();
            }
        }
    }

    if let Some(crumbs) = entry("breadcrumbs").and_then(|b| b["values"].as_array())
        && !crumbs.is_empty()
    {
        const MAX: usize = 30;
        let skip = crumbs.len().saturating_sub(MAX);
        o.push_str("\n## Breadcrumbs\n\n");
        if skip > 0 {
            writeln!(o, "_(showing last {MAX} of {})_\n", crumbs.len()).unwrap();
        }
        o.push_str("| Time | Level | Category | Message |\n|---|---|---|---|\n");
        for c in &crumbs[skip..] {
            let mut msg = s(c, "message").unwrap_or("").to_string();
            if let Some(d) = c
                .get("data")
                .filter(|d| d.as_object().is_some_and(|d| !d.is_empty()))
            {
                if !msg.is_empty() {
                    msg.push(' ');
                }
                msg.push_str(&d.to_string());
            }
            let msg: String = msg.replace('|', "\\|").replace('\n', " ");
            let msg = truncate(&msg, 300);
            writeln!(
                o,
                "| {} | {} | {} | {} |",
                s(c, "timestamp").unwrap_or(""),
                s(c, "level").unwrap_or(""),
                s(c, "category").or(s(c, "type")).unwrap_or(""),
                msg
            )
            .unwrap();
        }
    }

    if let Some(tags) = event["tags"].as_array().filter(|t| !t.is_empty()) {
        o.push_str("\n## Tags\n\n");
        for t in tags {
            writeln!(o, "- **{}**: {}", scalar(&t["key"]), scalar(&t["value"])).unwrap();
        }
    }

    if let Some(user) = event["user"].as_object() {
        let fields: Vec<_> = ["id", "email", "username", "ip_address"]
            .iter()
            .filter_map(|k| {
                user.get(*k)
                    .filter(|v| !v.is_null())
                    .map(|v| (*k, scalar(v)))
            })
            .filter(|(_, v)| !v.is_empty())
            .collect();
        if !fields.is_empty() {
            o.push_str("\n## User\n\n");
            for (k, v) in fields {
                writeln!(o, "- **{k}**: {v}").unwrap();
            }
        }
    }

    if let Some(contexts) = event["contexts"].as_object().filter(|c| !c.is_empty()) {
        o.push_str("\n## Contexts\n");
        for (name, ctx) in contexts {
            let Some(ctx) = ctx.as_object() else { continue };
            write!(o, "\n### {name}\n\n").unwrap();
            for (k, v) in ctx {
                if k == "type" || v.is_null() {
                    continue;
                }
                writeln!(o, "- **{k}**: {}", truncate(&scalar(v), 500)).unwrap();
            }
        }
    }

    o
}

fn stacktrace(o: &mut String, frames: &[Value], platform: Option<&str>, max_frames: usize) {
    let any_in_app = frames.iter().any(|f| f["inApp"] == true);
    o.push_str("### Stack trace (most recent call first)\n\n");
    let total = frames.len();
    // Frames arrive oldest-first.
    for f in frames.iter().rev().take(max_frames) {
        let in_app = f["inApp"] == true;
        let func = s(f, "function").unwrap_or("<unknown>");
        let file = s(f, "filename")
            .or(s(f, "absPath"))
            .or(s(f, "module"))
            .or(s(f, "package"))
            .unwrap_or("<unknown>");
        let mut loc = file.to_string();
        if let Some(l) = f["lineNo"].as_u64() {
            write!(loc, ":{l}").unwrap();
            if let Some(c) = f["colNo"].as_u64().filter(|c| *c > 0) {
                write!(loc, ":{c}").unwrap();
            }
        }
        let marker = if in_app { " (in app)" } else { "" };
        writeln!(o, "- `{func}` at `{loc}`{marker}").unwrap();

        // Source context only for app frames (or all, if nothing is marked in-app).
        if in_app || !any_in_app {
            if let Some(ctx) = f["context"].as_array().filter(|c| !c.is_empty()) {
                let line_no = f["lineNo"].as_u64();
                writeln!(o, "\n  ```{}", lang(platform)).unwrap();
                for line in ctx {
                    let n = line[0].as_u64();
                    let arrow = if n.is_some() && n == line_no {
                        ">"
                    } else {
                        " "
                    };
                    writeln!(
                        o,
                        "  {arrow} {:>5} | {}",
                        n.map(|n| n.to_string()).unwrap_or_default(),
                        line[1].as_str().unwrap_or("").trim_end()
                    )
                    .unwrap();
                }
                o.push_str("  ```\n\n");
            }
            if let Some(vars) = f["vars"].as_object().filter(|v| !v.is_empty()) {
                o.push_str("  Locals:\n");
                for (k, v) in vars {
                    writeln!(o, "  - `{k}` = `{}`", truncate(&scalar(v), 200)).unwrap();
                }
                o.push('\n');
            }
        }
    }
    if total > max_frames {
        writeln!(o, "- _… {} more frames omitted_", total - max_frames).unwrap();
    }
}

pub fn truncate(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}
